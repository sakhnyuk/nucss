import { engine } from './engine'

/** What a transition event tells: CSS's `TransitionEvent.propertyName` and `elapsedTime` (seconds). */
export type TransitionEvent = { propertyName: string; elapsedTime: number }

/** What an animation event tells: CSS's `AnimationEvent.animationName` and `elapsedTime` (seconds). */
export type AnimationEvent = { animationName: string; elapsedTime: number }

/**
 * The motion events of a component with a `className`, named as React names the DOM's. The engine
 * times them by its own clock (they are not Core Animation callbacks) and sends them outside any
 * layout; a component without a handler costs nothing.
 */
export type MotionEventProps = {
  onTransitionRun?: (event: TransitionEvent) => void
  onTransitionStart?: (event: TransitionEvent) => void
  onTransitionEnd?: (event: TransitionEvent) => void
  onTransitionCancel?: (event: TransitionEvent) => void
  onAnimationStart?: (event: AnimationEvent) => void
  onAnimationIteration?: (event: AnimationEvent) => void
  onAnimationEnd?: (event: AnimationEvent) => void
  onAnimationCancel?: (event: AnimationEvent) => void
}

/** The engine's `NUCMotionEvent` bits. */
const TRANSITION_RUN = 1
const TRANSITION_START = 2
const TRANSITION_END = 4
const TRANSITION_CANCEL = 8
const ANIMATION_START = 16
const ANIMATION_ITERATION = 32
const ANIMATION_END = 64
const ANIMATION_CANCEL = 128

type Handler = (event: never) => void
type Listening = { layoutNodePtr: number }

/** The handlers of each node that listens, by its `layoutNodePtr`, then by event bit. */
const handlers = new Map<number, Map<number, Handler>>()
let installed = false

/** The one listener the engine calls: it finds the node's handler for the event. */
function install(): void {
  if (installed) return
  installed = true
  engine.setMotionListener((layoutNodePtr, kind, name, elapsed) => {
    const handler = handlers.get(layoutNodePtr)?.get(kind) as ((event: unknown) => void) | undefined
    if (!handler) return
    handler(kind < ANIMATION_START ? { propertyName: name, elapsedTime: elapsed } : { animationName: name, elapsedTime: elapsed })
  })
}

/** A prop setter for one event: keeps the handler and tells the engine which events the node listens to. */
function on(bit: number) {
  return (view: Listening, handler: Handler | undefined): void => {
    const node = view.layoutNodePtr
    let own = handlers.get(node)
    if (handler) {
      install()
      if (!own) handlers.set(node, (own = new Map()))
      own.set(bit, handler)
    } else if (own) {
      own.delete(bit)
      if (own.size === 0) handlers.delete(node)
    } else {
      return
    }
    let mask = 0
    for (const b of handlers.get(node)?.keys() ?? []) mask |= b
    engine.setMotionEvents(node, mask)
  }
}

/** The prop setters of {@link MotionEventProps}, for `registerView`. */
export const motionEventSetters = {
  onTransitionRun: on(TRANSITION_RUN),
  onTransitionStart: on(TRANSITION_START),
  onTransitionEnd: on(TRANSITION_END),
  onTransitionCancel: on(TRANSITION_CANCEL),
  onAnimationStart: on(ANIMATION_START),
  onAnimationIteration: on(ANIMATION_ITERATION),
  onAnimationEnd: on(ANIMATION_END),
  onAnimationCancel: on(ANIMATION_CANCEL),
}
