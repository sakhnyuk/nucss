// When the animator runs: the decisions of the clock, with nothing of a platform in them
// (`MotionClock` gives them a Choreographer and a Handler; the tests a fake of both).
//
// Two parties want time. The engine asks through `schedule` (nucss_engine.h): a tick at
// every display frame while it lays out per frame, or one tick after a delay (a discrete value's
// flip, a `display` hold, a motion event). The views this host animates itself ask through what
// their sampling answers: frames while a value moves, one wake when a delay ends, nothing while
// nothing changes with time.
//
// One frame callback serves both, in this order: the engine's tick at the frame's time (it lays
// out and hands over paint and records, so the views' models change first), then every view with
// running motion is sampled at the same time. A frame is asked for only while somebody needs one.

package com.nucss.motion
/** When a client must be sampled next: a time on the clock, [FRAMES] or [NEVER]. */
object Wake {
  /** At every display frame. */
  const val FRAMES = Double.NEGATIVE_INFINITY
  /** Not until something changes it. */
  const val NEVER = Double.POSITIVE_INFINITY
}

class MotionSchedule(private val platform: Platform, private val engine: Engine) {
  interface Platform {
    /** Seconds on the clock the frames' times are on. */
    fun now(): Double

    /** Asks for [frame] once, at the next display frame. Not called again before that frame. */
    fun postFrame()

    fun cancelFrame()

    /** Asks for [timer] once in `delay` seconds; replaces a pending timer of the same kind. */
    fun postTimer(kind: Int, delay: Double)

    fun cancelTimer(kind: Int)
  }

  fun interface Engine {
    /** `nuc_motion_tick`. */
    fun tick(now: Double)
  }

  /** What this host animates: one per view with running motion. */
  interface Client {
    /** Shows what the view shows at `now`; answers when it must be sampled next ([Wake]). */
    fun sample(now: Double): Double

    /** `false`: it left (its view is gone or detached) and is dropped. */
    val alive: Boolean
  }

  companion object {
    /** The engine's one-shot tick. */
    const val ENGINE_TIMER = 0
    /** The earliest moment a client asked to be sampled at. */
    const val CLIENT_TIMER = 1
  }

  /** The engine wants a tick at every frame. */
  private var engineFrames = false
  private var engineTimer = false
  private val clients = ArrayList<Client>()
  /** When each client wants its next sample, beside [clients]. */
  private val wakes = ArrayList<Double>()
  /** The time each client was last sampled at (by a frame, or by its owner when it called [wake]). */
  private val sampledAt = ArrayList<Double>()
  private var framePosted = false
  private var clientTimerAt = Wake.NEVER
  /** The time of the frame being handled; `null` outside one. */
  private var frameTime: Double? = null
  /** Nothing runs while the app is not shown; what was wanted is asked for again at [resume]. */
  private var paused = false
  private var engineTimerMissed = false

  /** Frames handled (measuring). */
  var frames = 0L
    private set

  /**
   * Measuring: when set, each frame says how long the engine's tick took (seconds; negative: the
   * engine wanted none), how long the clients' sampling took and how many clients were sampled.
   */
  var measure: ((tick: Double, sampling: Double, sampled: Int) -> Unit)? = null

  /** The time records and paint that arrive now belong to: the frame's inside one, else the clock's. */
  fun now(): Double = frameTime ?: platform.now()

  val isIdle: Boolean get() = !framePosted && !engineTimer && clientTimerAt == Wake.NEVER

  /** The engine's `schedule(mode, delay)`: 0 no longer, 1 every display frame, 2 once in `delay` seconds. */
  fun engineSchedule(mode: Int, delay: Double) {
    if (engineTimer) {
      platform.cancelTimer(ENGINE_TIMER)
      engineTimer = false
    }
    engineTimerMissed = false
    when (mode) {
      1 -> {
        engineFrames = true
        wantFrame()
      }
      2 -> {
        engineFrames = false
        if (paused) {
          engineTimerMissed = true
        } else {
          engineTimer = true
          platform.postTimer(ENGINE_TIMER, maxOf(delay, 0.0))
        }
      }
      else -> engineFrames = false
    }
  }

  /**
   * A client was just sampled by its owner (records or paint arrived for its view) and `wake` is
   * what that answered: it is sampled again when that says, not in the frame being handled.
   */
  fun wake(client: Client, wake: Double) {
    val i = clients.indexOfFirst { it === client }
    if (i >= 0) {
      wakes[i] = wake
      sampledAt[i] = now()
    } else if (wake != Wake.NEVER) {
      clients.add(client)
      wakes.add(wake)
      sampledAt.add(now())
    }
    // Inside a frame the frame's end drops who left and asks for what is wanted.
    if (frameTime == null) {
      drop()
      arrange()
    }
  }

  /** The frame callback: `time` is the frame's, on the clock of [Platform.now]. */
  fun frame(time: Double) {
    framePosted = false
    if (paused) return
    frames++
    frameTime = time
    val measure = measure
    var tick = -1.0
    var sampled = 0
    val start = if (measure != null) platform.now() else 0.0
    var afterTick = start
    try {
      if (engineFrames) {
        engine.tick(time)
        if (measure != null) {
          afterTick = platform.now()
          tick = afterTick - start
        }
      }
      // By index: a tick or a sample may add clients (a view whose transition starts in this frame).
      var i = 0
      while (i < clients.size) {
        val c = clients[i]
        if (!c.alive) {
          wakes[i] = Wake.NEVER
        } else if (wakes[i] <= time && sampledAt[i] != time) {
          sampledAt[i] = time
          wakes[i] = c.sample(time)
          sampled++
        }
        i++
      }
    } finally {
      frameTime = null
    }
    measure?.invoke(tick, platform.now() - afterTick, sampled)
    drop()
    arrange()
  }

  /** The clients that want nothing more leave. */
  private fun drop() {
    for (j in clients.indices.reversed()) {
      if (wakes[j] == Wake.NEVER) {
        clients.removeAt(j)
        wakes.removeAt(j)
        sampledAt.removeAt(j)
      }
    }
  }

  /** A timer fired. */
  fun timer(kind: Int) {
    when (kind) {
      ENGINE_TIMER -> {
        if (!engineTimer) return
        engineTimer = false
        engine.tick(platform.now())
      }
      CLIENT_TIMER -> {
        clientTimerAt = Wake.NEVER
        // The clients that are due are sampled in a frame, at the frame's time.
        if (clients.isNotEmpty()) wantFrame()
      }
    }
  }

  /** The app is no longer shown: no frame and no timer until [resume]. */
  fun pause() {
    if (paused) return
    paused = true
    if (framePosted) {
      platform.cancelFrame()
      framePosted = false
    }
    if (engineTimer) {
      platform.cancelTimer(ENGINE_TIMER)
      engineTimer = false
      engineTimerMissed = true
    }
    if (clientTimerAt != Wake.NEVER) {
      platform.cancelTimer(CLIENT_TIMER)
      clientTimerAt = Wake.NEVER
    }
  }

  /** The app is shown again: motion goes on where time has brought it. */
  fun resume() {
    if (!paused) return
    paused = false
    if (engineTimerMissed) {
      // Whatever the engine waited for is due or will be asked for again by this tick.
      engineTimerMissed = false
      engineTimer = true
      platform.postTimer(ENGINE_TIMER, 0.0)
    }
    arrange()
  }

  private fun wantFrame() {
    if (framePosted || paused) return
    framePosted = true
    platform.postFrame()
  }

  /** Asks the platform for what the engine and the clients want next. */
  private fun arrange() {
    if (paused) return
    var earliest = Wake.NEVER
    for (w in wakes) if (w < earliest) earliest = w
    if (engineFrames || earliest == Wake.FRAMES) {
      if (clientTimerAt != Wake.NEVER) {
        platform.cancelTimer(CLIENT_TIMER)
        clientTimerAt = Wake.NEVER
      }
      wantFrame()
      return
    }
    if (earliest == Wake.NEVER) {
      if (clientTimerAt != Wake.NEVER) {
        platform.cancelTimer(CLIENT_TIMER)
        clientTimerAt = Wake.NEVER
      }
      return
    }
    if (earliest != clientTimerAt) {
      clientTimerAt = earliest
      platform.postTimer(CLIENT_TIMER, maxOf(earliest - platform.now(), 0.0))
    }
  }
}

/**
 * Re-entrancy-safe host lifecycle adapter for [MotionSchedule].
 *
 * - Sets [watching] before calling [attach] so a synchronous `onStart` -> `onAppShown` -> `engineSchedule`
 *   re-entry cannot attach a second observer.
 * - Pauses [schedule] only inside `beforeAttach` when a host lifecycle actually attaches.
 * - Leaves [schedule] untouched (no `pause()` / `resume()` thrashing, no waking a stopped clock) when [attach]
 *   returns `false`.
 */
class MotionLifecycleGate(
  private val schedule: MotionSchedule,
  private val onAppShown: () -> Unit,
  private val onRunEnded: () -> Unit,
  private val attach: (
    beforeAttach: () -> Unit,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onDestroy: () -> Unit,
  ) -> Boolean,
) {
  var watching: Boolean = false
    private set

  fun watch() {
    if (watching) return
    watching = true
    var attached = false
    try {
      attached = attach(
        { schedule.pause() },
        {
          onAppShown()
          schedule.resume()
        },
        {
          schedule.pause()
          onRunEnded()
        },
        {
          watching = false
        },
      )
    } finally {
      if (!attached) watching = false
    }
  }
}
