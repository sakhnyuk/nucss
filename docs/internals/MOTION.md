# Motion: how transitions and animations run

How CSS transitions and animations are decided in the engine and played on iOS and Android, what each host cannot
do, and what motion costs. For contributors to the engine or to a host. What an app author can write is in
[MOTION.md](../MOTION.md).

## Who does what

The engine decides, the host plays.

| Part | Role |
|---|---|
| `crates/css-motion` | Platform-independent: `transition-*` and `animation-*` paired as CSS pairs them, easing functions, the spring in closed form, the timing model, the motion records. |
| The engine, `crates/nucss-engine/src/motion.rs` | Ties motion to the layout nodes: the host's animator, the clock, a node's motion state. |
| The iOS host, `packages/nitro-ui/ios/Motion` | Describes each animation to Core Animation, which plays it in the render server. |
| The Android host, `…/css/motion` | Samples every running animation itself at each frame, on the UI thread. |

The engine never computes what is on screen in the middle of a compositor animation. It keeps the time, which is
all that CSS's rules for retargeting and reversing need, and the host animates from the value on screen. Layout
properties and text metrics are different: no compositor animates them, so the engine steps them itself and lays
out at every frame ([Layout per frame](#layout-per-frame)).

The spring of `-nuc-spring()` and its settle time are computed in Rust and sent as numbers. The hosts do not
compute them.

## C ABI

In `crates/nucss-engine/include/nucss_engine.h`:

```c
void nuc_set_animator(double (*now)(void),
                      void (*motion)(void* owner, const uint8_t* records, size_t length),
                      void (*schedule)(uint8_t mode, double delay),
                      void (*event)(struct NLNode* node, uint8_t kind, const char* name, size_t length,
                                    double elapsed));
void nuc_set_node_animator(/* the same; motion(struct NLNode* node, …) returns bool */);
void nuc_motion_tick(double now);
void nuc_set_reduced_motion(bool reduce);
void nuc_node_set_motion_events(struct NLNode* node, uint8_t mask);
```

| Callback | Meaning |
|---|---|
| `now()` | Seconds on a monotonic clock. |
| `motion()` | A node's motion records, immediately before the paint batch they belong to. |
| `schedule(mode, delay)` | The engine wants `nuc_motion_tick`: 0 no longer, 1 every display frame, 2 once in `delay` seconds. |
| `event()` | A motion event of a node that listens. `kind` is one `NUCMotionEvent` bit, `name` the CSS property or the animation's name. May be NULL. |

- `motion()` is addressed as the registered painter is: by the node's owner with `nuc_set_animator` (iOS), by the
  node with `nuc_set_node_animator` (Android).
- A node animator answers whether it found the view. On `false` the engine keeps the records with their paint for
  the next solve, or for the host's `nuc_deliver_held`, and moves them on by the time they waited: a transition's
  delay shrinks, a running animation's `elapsed` grows.
- A host without an animator gets no motion records. Every change arrives as plain paint and nothing animates.

## Motion records

`crates/css-motion/src/wire.rs` is the reference: the encoder, and the decoder that a host's reader must match.
The format is little-endian with nothing aligned. Every record carries its length, so a host skips a kind it does
not know.

```text
batch     = record*
record    = kind:u8 length:u32 payload[length]

1 Transition  style:u16 duration:f32 delay:f32 easing flags:u8 [from:StyleValue] [n:u8 velocity:f32 × n]
2 Cancel      style:u16
3 Animations  count:u16 animation × count

animation = id:u32 name:(len:u16 utf8) duration:f32 delay:f32 iterations:f32 direction:u8 fill:u8 paused:u8
            elapsed:f32 easing tracks:u16 track × tracks
track     = style:u16 frames:u16 frame × frames
frame     = offset:f32 easing has_value:u8 [value:StyleValue]
easing    = 0 x1:f32 y1:f32 x2:f32 y2:f32            cubic-bezier (the keywords too; linear is 0 0 1 1)
          | 1 count:u16 position:u8                  steps()
          | 2 n:u8 (input:f32 output:f32) × n        linear() (at most 64 points)
          | 3 stiffness:f32 damping:f32 settle:f32   a spring of mass 1, settle in ms
```

Times are in ms and relative. `style` is a `css_schema::StyleProp` code, and a value is written by css-paint's
`write_style_value`. `linear()` points (`n:u8`, at most 64) and transition start velocities (`n:u8`, at most 3
components) fit in a byte; `animations`, `tracks`, and `frames` use `u16`.

- **Transition.** The paint record of `style` in the batch that follows animates to its new value over `duration`
  after `delay`. A negative delay starts it that far in. It starts from the value on screen, or from `from` when
  flag 1 is set (`@starting-style`: nothing is on screen yet). Flag 2 adds start velocities in units per second,
  for a spring that takes over a running transition. For a spring, `duration` is the perceptual duration and the
  animation lasts `settle`.
- **Cancel.** The running transition of `style` stops, and the view shows its model value.
- **Animations.** The node's whole list in `animation-name` order; a later animation wins a style that both set.
  The host starts the ids it does not have, at `elapsed` ms into their time with the delay included. It stops the
  ids no longer listed. It updates in place, keeping its clock, the ids whose key frames or play state changed. A
  frame without a value takes the view's base value. `iterations` −1 is `infinite`. A spring in a keyframe segment
  arrives as `linear()` points.

A paint record with neither a `Transition` nor a `Cancel` leaves a running animation alone: the value under it
changed, not the transition.

In the compiled stylesheet, `transition-behavior` and `animation-composition` are the longhands 189 and 190 of
`css_schema::StyleProp`.

## Transitions

### In the engine

`crates/css-motion/src/transitions.rs` applies CSS Transitions 1 §3 to the diff of a node's visual styles at every
style change.

- The item of `transition-property` that applies is the last one that names the style or `all`. Lists repeat as
  CSS repeats them. A transition needs a combined duration above 0.
- A change in flight starts from where the style is. A change back to where it came from is a reversal: the
  duration and a negative delay are shortened by the share of the way already covered (§3.1).
- A transition is cancelled when its property leaves `transition-property` or its value jumps.
- A value that does not interpolate (a keyword, shadow lists that disagree on `inset`) changes at once. With
  `transition-behavior: allow-discrete` it changes when the easing reaches 50 %: the engine holds the value and
  asks the host for a wake.
- A node styled for the first time never transitions.
- A used value that follows the box (a radius in percent) transitions only when the style change changed its
  declaration, not when the box alone changed.
- "Not declared" counts as the CSS initial value for the decision. On screen the host animates from or to the
  view's own value.

### On iOS

| Style | How it animates |
|---|---|
| `opacity` | `layer.opacity`. |
| `translate`, `rotate`, `scale` | Their own sub-key paths while the matrix is theirs alone, so a whole turn turns. Otherwise the matrix. |
| `transform`, `transform-origin`, `perspective*` | `layer.transform` and `sublayerTransform`, with Core Animation's matrix interpolation. A view turned in 3D holds its parent's perspective in its own matrix, drawn flat ([stacking](../STACKING.md#boxes-turned-in-3d)): a transition of the parent's `perspective` animates those children's matrices with the same timing. |
| `background-color`, border and outline colors | The layer's color, or the painter's shape layers. |
| `border-*-radius` | One layer's `cornerRadius` when all four corners are alike at both ends. Otherwise the box's shapes are drawn per display frame into key frames, once. |
| `box-shadow` | Each shadow layer's offset, radius, color and path. The shorter list is padded with transparent shadows. |
| `color` of a text | A layer masked by the glyphs animates its background (`TextColor.swift`). |
| `outline-width`, `outline-offset` | The ring is drawn for each display frame until both are at rest, once. |
| `clip-path` | The clip layer's path, between paths of the same commands. |
| `filter` | `opacity()` as the layer's opacity; `drop-shadow()` as the layer's shadow. |
| `text-decoration-color` | A layer of its own, masked by the decoration lines. |
| Easing | Cubic as a timing function, `steps()` and `linear()` as key frames, `-nuc-spring()` as a `CASpringAnimation` with the engine's numbers. |
| Delay, reversing | `beginTime` with a backwards fill; the engine's shortened duration. |
| A discrete value with `allow-discrete` | Plain paint at the engine's wake. |

Limits of the iOS host:

| Limit | Detail |
|---|---|
| Color interpolation | Core Animation interpolates by component in the layer color's space. CSS interpolates premultiplied. Only fades to and from transparent are corrected. |
| A box-dependent value during a transition | When the box changes, the running animation keeps its old end until it finishes. |
| An outline that is not `solid` | Its width and offset change at once. |
| A view that clips its content and has an outline | A ring that shrinks is cut to its final ring on the way. |
| `opacity` and `filter: opacity()` together | In one style change, the layer's opacity animates with `opacity`'s timing. |
| `@keyframes` of a parent's `perspective` | The children turned in 3D keep the base perspective; a debug build reports it. |
| A view turned in 3D under a parent's `perspective` that moves while its matrix transitions | The transition keeps its old end until it finishes. |
| Inside NitroUI's `view.animate` block | A batch with transitions is applied without UIKit's implicit animations. Read in the code, not tried. |

## Keyframe animations

In the engine (`crates/css-motion/src/animations.rs`):

- A node's `animation-*` lists are paired by `animation-name`. A new name starts, a name that stays keeps its run,
  a name that left stops. A name must leave and return to restart. A name listed twice is two animations, matched
  from the end.
- The `@keyframes` rule of a name is the last one of the highest layer whose media condition holds. A name without
  a rule is a compiler warning.
- Its frames are computed for the node as the node's own values are (its `var()`s, its font size,
  `currentcolor`), once per cascade result, so alike nodes share them.
- A frame whose value follows the box (a percentage in `translate`, a radius) is computed at frame delivery and
  again when the box changes. The run keeps its id.
- Frames of one offset merge. A style without a frame at 0 % or 100 % gets one with no value there: CSS's implicit
  key frames.
- `animation-play-state: paused` freezes the elapsed time.
- The record is sent only when the list or its key frames changed.

On iOS (`KeyframeRunner.swift`) each animation and key path is one `CAKeyframeAnimation`, kept on the layer until
the list changes.

| CSS | Core Animation |
|---|---|
| Direction | The order of the key frames and `autoreverses`. |
| Iterations | `repeatCount`. |
| Fill | `fillMode`, plus a held value at the CSS end for `forwards`. |
| Delay | `beginTime`. |
| Pause | `speed` 0 at a time offset. |

- The individual transforms animate on their own sub-key paths. When one of them needs a matrix (an author's
  `transform`, an origin away from the centre), the view's matrix is composed in the render server from one factor
  per property, each with its own animation's timing (`KeyframeTransforms.swift`).
- A view's keyframe animations are built again after every paint batch of that view and on a new size, because a
  base value or a layer may have changed.
- Every build puts each animation where the engine's clock says it is: the record carries how far the animation
  is, the host keeps the media time its active time began (`KeyframeRunner.Run`), and `beginTime` is that moment.
  A build is never a restart.

### Animations taken off the layers

An animation can be taken off a layer by someone else: UIKit removes every animation of a list cell's views when it
reuses the cell (`prepareForReuse`), and NitroUI's `List` keeps a row's views in the cell. The engine counts such
an animation as running and sends no record. So a view with keyframe animations has two things on it
(`Motion/WindowWatch.swift`):

- **A delegate of its animations** (`AnimationsStopped`, one per build). Core Animation tells it when an
  animation stops before its end. If one of the build's animations is then missing from its layer, the
  animations are built again in the next layout pass, before the frame is drawn. The runner's own removals are
  not a loss: a build takes the old ones off and puts the new ones on in one step.
- **A watch layer** (`WindowWatch`, named `nucss.window`): a layer of nucss's on the view's layer, with no size
  and nothing to draw. Core Animation says "stopped" once per animation, and says it also when the layer leaves
  its window with the animation still on it (a screen that goes under another one, another tab). An animation
  taken off after that is not reported. Core Animation also tells a layer when it comes into a window's layer
  tree (the layer event `kCAOnOrderIn`): then the watch has the animations built again if one was reported
  stopped while the view was away or is missing, in the layout pass that follows the event. The new animations
  are reported again.

Both go through the same build as a record does, so an animation that was lost for a while is where it would be
had it never been lost: an animation that ended does not play again, an infinite one is in step with the rows
around it.

An animation added to a layer outside a window is kept, and plays when the layer comes into one: a view styled
before it is on screen needs neither of the two.

| | Cost |
|---|---|
| A view without keyframe animations | Nothing: no layer, no delegate, no callback. |
| A view with them, per frame | Nothing. |
| A view with them comes into a window | One check per animation that it is on its layer; a build if the view left a window with them before, or one is missing. |
| Its animations are taken off | One build. |

When something takes the animations off as they are added (eight builds in a row, each lost within 50 ms), the
runner builds once a second until a build stays.

A **transition** in flight is taken off the same way, and is not put back: the host keeps nothing of a
transition once it is added (the value on screen at its start is gone), and Core Animation reports its end, so
what the transition kept for itself (a text's color layer, the box's layers) is settled. The view shows the
transition's end value from then on.

### Key frames of what the box draws

Radii, `box-shadow`, `outline-width` and `outline-offset` are not layer properties: the box computes its paths
from them. `KeyframeBox.swift` samples the animation once per display frame of one iteration. Each style is
interpolated between its own key frames, the box's geometry is computed from them, and every layer that follows
the geometry gets its value at that frame. Core Animation plays those key frames with the animation's iterations,
direction, fill, delay and pause.

- While such key frames run, the box draws what they need: its painter whatever its radii, a layer for every
  shadow any key frame has, the outline's ring at no width, `clip-path: none` as a path.
- `clip-path` animates between paths of the same commands. Other paths, and `none`, switch at the eased middle.
- `filter`: `opacity()` is sampled as a product with the same animation's `opacity`. `drop-shadow()` animates the
  layer's shadow between its key frames. Functions the painter does not draw stay undrawn.
- With two keyframe animations, one of `opacity` and one of `filter: opacity()`, the one with the `filter` takes
  the layer's opacity.
- The sampled key frames are built once, when the animation starts or the view is resized. While they play, the
  main thread is idle.

Not checked on screen: `steps()` and a `forwards` fill of these key frames, and a resize of the view during them.

### Layout properties in key frames

A keyframe animation is the host's to play only for what a compositor animates. Its layout properties are stepped
by the engine with `crates/css-motion/src/sample.rs`: where an animation is in its time (delay, fractional
iterations, the four directions, the four fill modes, by Web Animations' timing model), and where a progress is
among key frames that each have their own easing.

- A frame that declares layout longhands gets the layout style that the node would have with them over its own
  declarations. Each property becomes a track, built as the visual tracks are. A layout track never goes on the
  wire.
- While such an animation is in its iterations and not paused, the node is laid out at every display frame. An
  animation of a property shows over a transition of it. Before its delay ends the engine asks for one wake, and
  after its end or while paused for nothing. An infinite animation keeps the display link on.
- The 27 properties of `interp::LAYOUT` interpolate between their key frames as in transitions: in flight a whole
  number of grid steps from the segment's end key frame ([Layout per frame](#layout-per-frame)), exact at a key
  frame.
- A value that does not interpolate (`auto`, a sizing keyword, a keyword longhand such as `flex-direction`,
  `inherit`) switches at the eased middle of its segment. Its declarations join the node's cascade while that key
  frame shows, above the normal declarations and below the `!important` ones, where CSS Cascade 5 puts
  animations. The node is cascaded again when they change, a few times in an iteration, and does not share its
  cascaded style.
- An `!important` declaration of a property beats an animation of it.

Limits:

| Limit | Detail |
|---|---|
| `display` in `@keyframes` | Left out with a compiler warning. A `display` transition with `allow-discrete` shows and hides an element. |
| Visual key frames and `!important` | A visual key frame's declarations go after the node's `!important` ones. |
| A frame's layout value | Computed without the node's `layout` prop and without `inherit` from the parent. |
| Several animations of one layout property | The later one in `animation-name` order shows. |

### Composition

`animation-composition: add | accumulate` is computed in Rust (`crates/css-motion/src/compose.rs`) over the node's
own value, so a host plays it as it plays `replace`.

- For what a host animates, the key frames of an animation that adds are folded with the node's own value when
  the record is built. A change of the value under it sends the key frames again, and the run keeps its id.
- For what the engine steps, a key frame's value is added to the node's own at every frame.
- Numbers and lengths sum, with `opacity` clamped. Colors sum by channel, clamped. Transform lists append for
  `add`; for `accumulate` they add function by function when the functions match. Shadow and filter lists append
  for `add` and pair up for `accumulate`.

| Limit | Detail |
|---|---|
| Adding over another running animation of the same property | It adds to the node's own value, not to that animation's. |
| A color only the host resolves, a clip path, a keyword | Not added: the key frame's own value shows. |
| Accumulating transform lists that do not match | They are appended. CSS accumulates their matrices. |

## Entering and leaving

- **`@starting-style`** (CSS Transitions 2 §3.3). A node that starts being rendered, at its first style or back
  from `display: none`, transitions from its style with the matching `@starting-style` rules applied. That second
  cascade is computed only for a node that such a rule matches and that has transitions, and it is shared like the
  style. Each style that differs gets a `Transition` record with an explicit `from`. A value that needs the box
  (`translate: 0 -100%`) is computed at the node's first frame.
- **A layout property in `@starting-style`** is a start too. The node's first frame lays it out at its starting
  values and the frames after move it, so a new row can open its own place: `@starting-style { .row { height: 0 } }`.
- **`display: none`** cancels the node's transitions and stops its animations. Showing it again starts the
  animations from their start.
- **`transition: display <time> allow-discrete`.** A node whose style becomes `display: none` keeps its display
  for the transition's time, so its other transitions are seen. Then the engine lays out by itself, from a
  one-shot wake. Shown again within that time, it never left: an ordinary reversal.

Limits beyond the authors' page: a text metric in `@starting-style` is not a start, and descendants of a
`display: none` node keep their motion state.

## Layout per frame

A transition of a layout property is not approximated with a transform. The engine keeps the style that the node's
CSS says and lays the node out with a copy whose transitioning properties are where their easing puts them at the
frame's time (`crates/nucss-engine/src/motion_layout.rs`).

1. `schedule(1)` turns on the host's display link.
2. Every `nuc_motion_tick` steps the styles, marks those nodes dirty and lays out. Taffy's caches keep everything
   off the dirty chain untouched, and only frames that changed are delivered.
3. When the last transition ends, the link stops.

Start, a new target in flight, reversing and cancel follow the same §3 rules as visual styles. The value in flight
is exact, because the engine itself moves it.

- **Properties:** `width`, `height`, `min-*`, `max-*`, the four margins, paddings and insets, `row-gap`,
  `column-gap`, `flex-basis`, `flex-grow`, `flex-shrink`, the four border widths.
- **Lengths and percentages** interpolate as CSS Values 4 §3.4.2 says, through `calc(a × (1 − p) + b × p)`. The
  value in flight is a `calc()` in the engine's table, the one Taffy already resolves `calc()` through, so a
  percentage follows the containing block at every layout.
- **Sizing keywords** (`auto`, `min-content`, `max-content`, `fit-content`, `stretch`) interpolate with a length
  only when the element has `interpolate-size: allow-keywords`. A `width` or `height` keyword is then
  `calc-size(<keyword>, size)`. The keyword's size is measured before each layout from the box's last one, and
  once more after it when it moved, so content that grows in flight moves the end (`layout::measure_sizes`).
  `calc-size()` as written in `width` and `height` is the same expression.
- A solve that does not restyle the node leaves it where the last frame put it. The next frame moves it.

### Two rules that keep a frame cheap

Frames are snapped as Yoga snaps them: a size is the difference of two edges, each rounded at its absolute
position. A view that only moves by a fraction of a grid step can therefore get a size one step larger or smaller.
For UIKit that is a resize. A `UILabel` drops its text layout and draws its text again in the Core Animation commit
after the tick, and the painter draws the box's background layers again: a gradient drawn on the CPU costs
milliseconds. That commit costs more than the tick that caused it.

The grid is `1 / scale` pt of the node's scale: a device pixel on Android, a whole point on iOS, where NitroUI
creates every node at one pixel per point ([NitroUI](NITRO-UI.md), gap 1).

- **A length in flight is a whole number of grid steps from its end value** (`motion_layout::set_in_flight`). An
  interpolated length, percentage or `calc()` is laid out at its end value plus their difference rounded to the
  grid; with a percentage both are resolved against the same containing block at the layout
  (`Calcs::add_stepped`). So what follows a growing or moving block moves by whole steps and keeps its size. Rounding
  the distance to the end, not the value, keeps the sum of two values that move the other way with the same timing
  (one card's margin grows as the next one's shrinks): what follows them stays where it is. This departs from CSS by
  at most half a step, and only while the transition runs. The start and end values are the styles' own, and a size
  keyword's value (`calc-size()`) is left as it is.
- **A text styled by CSS has its measured size wherever it is** (`apply.rs`, after the snapping). A text with a
  `className` gets its measured width and height rounded up to the pixel, not the difference of its rounded
  edges. Where the rule of edges would give a device pixel more, the text's box is that pixel shorter. The glyphs
  do not move, and it shows only on a text with a background or a border of its own. A text without a `className`
  keeps Yoga's size.

### Cost

iPhone 16 Pro Max simulator (iOS 27.0), Release, Apple M4 Pro, 60 Hz. The time of one `nuc_motion_tick`, layout
and frame delivery to UIKit included, ms, the range of four runs. To print it, launch the app with
`-NitroCssMotionStats YES`: at the end of each run of frames the log gets the ticks, the gaps between frames, the
painted views a tick resized and the sets of background or mask layers drawn again. On `@nucss/rn` (React Native
Fabric), launching with `-NucRnMotionStats YES` logs the analogous per-run summary (`onFrame_us` breakdown across
motion tick, commit hook, measure, layout, and mount plus resize/redraw/reconcile counters), and iOS `CADisplayLink`
requests an 80–120 Hz range on ProMotion displays (`CAFrameRateRangeMake(80, 120, 120)`).

| Scene | tick p50 | tick p95 | tick max |
|---|---|---|---|
| A panel's `height` and `padding`; about 60 views move | 0.45–0.48 | 0.73–0.81 | 0.76–0.86 |
| `width` of a box whose text wraps again | 0.57–0.71 | 0.84–1.09 | 1.01–1.40 |
| `flex-grow`, `margin-top`, `gap` with a spring | 0.18–0.21 | 0.89–0.97 | 0.97–1.10 |
| The panel over 200 cards; 1,000 views move each frame | 0.79–1.36 | 3.29–3.91 | 3.53–3.93 |
| The text box over 200 cards | | 1.52–1.93 | 7.19–8.17 |
| `flex-grow` and `gap` over 200 cards | | 1.62–3.68 | 3.78–3.89 |

The whole frame, tick and Core Animation commit together, for the panel over 200 cards: mean 1.9 ms, p95 5 ms,
max 6 ms. Neither the panel nor the text box over 200 cards drops a frame at 60 Hz.

The showcase's Wallet block, a stack of cards whose `margin-top` goes from `calc(64px - 63.05%)` to `14px` in
420 ms and moves all the content under the stack, with gradient backgrounds drawn on the CPU: 24–26 frames a run,
no gap over 16.67 ms, tick max 0.33–0.80 ms, no layers drawn again, 3–12 ms of the main thread a run (Time
Profiler; nine runs of opening, switching and closing a card, the first open of the screen included).

Known costs:

- **A tick after idle frames is slow.** When 1,000 views move after frames without movement, the tick takes
  3–5 ms on this Mac whatever is resized: the processor's frequency and caches after idling. The first frame of
  an eased transition that moves anything is such a tick.
- **A frame in which a text's line count changes** costs 6.9 ms of tick and 2.4 ms of commit over 200 cards. It
  resizes about 137 cards whose height is a fraction of a pixel, which the rule of edges sizes by their position.
- **A box whose size changes in flight draws its background again** at every frame it changes size. A gradient the
  iOS painter draws on the CPU (radial, conic, repeating ones, a ramp in another color space) costs milliseconds of
  the main thread each time, a conic one of hundreds of bands over 100 ms. A box that only moves keeps its layers.
- **Nothing here is measured on a phone.** A 120 Hz phone has 8.3 ms a frame.

### Text metrics per frame

`font-size`, `line-height` and `letter-spacing` transition and animate in key frames, per frame
(`crates/nucss-engine/src/motion_metrics.rs`). A value in flight cannot be written into one label: the node's
children inherit it, and every `em` length under it follows it.

- The decision is made on the node's computed values. A container that declares `transition: font-size` moves
  every text under it and its own `padding: 1em`, as in a browser.
- The value in flight joins the node's cascade as a declaration, above the normal declarations and below the
  `!important` ones, and the node is styled again at every display frame. Its subtree follows through the normal
  restyle. The cascade of such a node runs twice while a value is in flight: once without it, to decide the
  transition, and once with it.
- A label gets its metric as plain paint at each frame and is measured again. No record goes to the host.
- A length interpolates with a length, and a multiple of the font size with another. `normal`, and a multiple
  against a length, change at once.
- A transition and a keyframe animation of the same metric on one node: the animation shows.

Cost, on the same simulator:

| Scene | tick p50 | tick p95 | tick max | frame gap p95 |
|---|---|---|---|---|
| A container, three texts, a chip sized in `em`, one text's size in key frames | 0.58–0.91 | 1.97–2.85 | 2.84–3.41 | 16.67 |
| The same container with 200 cards: 400 texts inherit the size | 2.90–3.02 | 15.3–15.8 | 16.4–17.8 | 45–48 |

A container that hands its size to 400 texts drops two of three frames. Every text is styled, measured and drawn
again at every frame, which is what animating a font size costs in a browser too. No approximation replaces it: a
scale transform would not rewrap. An author who needs it smooth animates `scale`.

## Events and reduced motion

- **Events.** The engine times them by its clock and sends them from `nuc_motion_tick`, never from inside a
  layout, because a handler may change styles. Only a node whose component passes a handler has events computed
  (`nuc_node_set_motion_events`). `transitionrun` goes out at the next turn of the run loop. A transition that
  the iOS host does not animate still reports its events.
- **Reduced motion.** The host sets the `prefers-reduced-motion` media feature with `nuc_set_reduced_motion`. On
  iOS it follows `UIAccessibility.isReduceMotionEnabled` and its change notification, without a relaunch. Nothing
  is switched off by itself, as on the web.

## What motion costs when nothing moves

The native Mac bench (`conformance/bench-all.ts --native`, 1000 cards, 5,336 nodes, Apple M4 Pro).
`NUC_ANIMATOR=1` registers a host animator that plays nothing, as an app has one.

| Case | Cost |
|---|---|
| No motion in the stylesheet | The motion code is never entered: the stylesheet sets one boolean. |
| A node whose rules declare none | One branch per style change. |
| `transition` declared on every node, none starts | First layout 3–4 % slower, a restyle of every node about 4 %. |
| 2,000 transitions start in one restyle | 0.2–0.5 ms on top, for deciding and encoding. Core Animation's share is not in it. |
| `* { transition: all 200ms }` | First layout about 6 % slower. Layout changes become transitions, so the restyle itself does not lay out. |

Three things keep these numbers low, and a change to the motion state should keep them:

- A node's motion state lives behind one pointer, and `Node::new` is `#[inline]`.
- Layout properties are compared as Taffy holds them, and only for a node with a layout transition declared or
  running.
- A node's text metrics are shared with its cascade result, and an unchanged result is known by its pointer.

In the app (iOS simulator, Release) every step of the cards bench is equal within the noise with and without the
motion code.

**The main thread is idle during compositor animations.** With six infinite keyframe animations on screen and no
touches, `sample <pid> 5` finds every main-thread sample in the run loop's wait and the process at 0.0–0.3 % of a
CPU. During a layout transition the main thread does run, by design.

## Android

Android plays the same records from the same engine decisions, through the same C ABI (`nuc_set_node_animator`,
registered in `packages/nitro-ui/android/jni/NucJni.cpp`). What differs is who shows a frame.

### Who plays

Android has no public service that plays an animation described ahead of time: the animator that runs on the
RenderThread is not in the public SDK, and a `ValueAnimator` updates on the main thread. So the Android host plays
**every frame itself, on the UI thread, from one `Choreographer` frame callback**. It uses no platform animator
class. Those scale every duration by the system's animator duration scale, and they cannot express `steps()`,
`linear()`, a spring with a start velocity, per-segment easing, fractional iterations, fills or a pause at an
offset.

For each view with motion (`motion/ViewMotion.kt`, nothing of `android.*` in it):

```text
shown(style) = the last keyframe animation in the list that has an effect on it now
            ?? the running transition's value
            ?? the model value (what the last paint batch set)
```

- The values are the engine's style values, interpolated in Kotlin (`StyleMix.kt`, `TransformMix.kt`) and drawn
  by the painter's own drawing code: the box drawable is drawn from the shown values, a label takes its color,
  the view's alpha and animation matrix are written.
- "From the value on screen" is exact: it is the value this host last computed.
- The timing model and the curves are ports of `css-motion`'s `sample.rs` and `easing.rs`.
- In a frame the engine's `nuc_motion_tick` runs first, then every view with running motion is sampled at the
  same time, so a `height` and an `opacity` of one transition are in step. A frame's time is the Choreographer's
  `frameTimeNanos`.
- A frame is asked for only while something moves. A delay is one timer. Nothing runs while the activity is
  stopped, and motion goes on by time afterwards.

### Differences from iOS

| | Android | iOS |
|---|---|---|
| A busy UI thread | Motion stops: a commit of 50 ms drops three frames of every animation, which then goes on at the right place. | Compositor animations keep running. |
| A running animation out of sight | Costs the UI thread at each frame. | Core Animation skips it. |
| A `drop-shadow()` over a subtree that animates | Cached `ALPHA_8` silhouette when animation stays inside an opaque clipping barrier (including masked barriers); `1/k`-downscaled `RenderNode` blur when the silhouette itself changes (API 31+). | The layer's shadow follows the animation. |
| Color interpolation | Premultiplied, as CSS says. | By component: differs between two translucent colors. |
| A paint record under a running transition | Moves the transition's end. | The old end stays until the animation finishes. |
| `transform` lists that do not match | Interpolated through their matrices. | Switch at the middle. |
| `box-shadow`'s explicit start in `@starting-style` | Used. | Not used: the shadow fades in from none. |
| `filter` | `opacity()` and the last `drop-shadow()` of a list (API 31). | `opacity()` and the last `drop-shadow()` of a list. |
| `prefers-reduced-motion` | The animator duration scale at 0. | Reduce Motion. |
| A reused list cell | The host plays every frame itself: nothing is lost. A view out of a window is not sampled, and is shown at the right place when it is back in one. | UIKit takes the animations off the cell's views. Keyframe animations are put back; a transition in flight is not ("Animations taken off the layers"). |

- The matrix interpolation takes a matrix apart into translation, rotation, skew and scale. CSS's separate method
  for 2D matrices is not implemented, so in-between frames can differ from a browser's where an axis is flipped.
- What the Android painter does not draw is not seen animating, and each is reported once in logcat: `clip-path`,
  `perspective` on a parent, `mix-blend-mode`, colors outside sRGB.
- A view's hit area does not follow its transform: the animation matrix draws, it does not move the view.

### Reduced motion

Settings › Accessibility › Color and motion › **Remove animations** sets the animator, transition and window
scales to 0. `prefers-reduced-motion: reduce` is the animator duration scale at 0: the scale that governs
animations inside an app. No other scale stretches CSS time. A change made while the app is behind Settings
reaches its observer about ten seconds late, so the setting is read again when the activity starts.

### Compared with iOS

The gallery's "Frozen" page (`bench/src/gallery/pages/MotionFrozenPage.tsx`) shows 18 animations paused by CSS at
fixed times, with `animation-play-state: paused` and a negative `animation-delay`. No clock is involved: both
platforms show what the engine's `elapsed` says. `scripts/motion-frozen.py` reads a screenshot and gives every
box's place, size, fill and color; given two screenshots, it lists the boxes that differ.

- Android reads as the CSS says. A 40 pt move is at 8.0, 18.0, 28.0, 38.0 and 47.7 pt, and `rgba(255, 0, 0, 0.25)`
  to `#0000ff` half-way is `#7f5fdf` over white, the premultiplied mix.
- Android against iOS: 86 of 90 boxes are equal within 1 pt of place and size, 4 % of fill and 4 levels of
  color. Three of the four that differ are moments of `transform` lists that do not match. The fourth is the
  antialiasing of a box turned 179.8°.
- The first row of the page holds animations paused at or past their end, or before their start without a
  backwards fill. Core Animation wraps a time offset at or past the end, and the row checks that the iOS host
  shows what the fill says there.

In time, six dots moving along six easing curves were recorded on both platforms at 30 frames a second. The curves
are the same, and Android is behind iOS by up to one frame of the recording (33 ms), which is the resolution of
the method.

### Speed on Android

**Every number here is the emulator's, not a device's**: AVD `nuc-android` (Android 16, 60 Hz, host GPU) on an
Apple M4 Pro, Release, NitroUI `15814d51d052`. ms, the range over the reports of a scene. The frame callback is
everything nucss does on the UI thread for a frame: the engine's tick and the sampling of the views. The
statistics come from the log tag `NitroCssMotion` ([ANDROID.md](ANDROID.md)).

| Scene | callback p50 | tick p50 | tick p95 | tick max |
|---|---|---|---|---|
| At rest: 14 views with infinite or filled animations | 0.24–0.27 | | | |
| A panel's `height` and `padding` | 0.23–0.35 | 0.27–0.29 | 0.61–0.83 | 0.6–6.5 |
| `width` of a box whose text wraps again | 0.21–0.41 | 0.29–0.30 | 0.49–4.6 | 0.6–4.6 |
| The panel over 200 cards | 0.26–0.34 | 1.2–1.5 | 3.1–7.5 | 3.1–7.5 |
| The text box over 200 cards | 0.26–0.34 | 0.41–0.47 | 1.5–3.6 | 1.6–8.2 |
| Text metrics: a container, three texts, a chip in `em` | 0.52–0.67 | 0.39–0.52 | 1.0–3.3 | 4.9–8.5 |

- Sampling 14 views takes 0.11–0.30 ms at the median. Most reports have a single frame of 3–10 ms. The cause is
  not known; the sampling allocates its values each frame, so the garbage collector is the first suspect.
- **A busy JS thread:** one commit that mounts 1,000 views while 14 animations run leaves a gap of 83 ms between
  two frames of the animations, four frames lost.
- **The emulator skips frames by itself.** With the page at rest, about a quarter of the frames come 33 ms after
  the one before. That is the emulator's drawing, not nucss's UI-thread time.
- With no motion declared, the cards bench is equal within the emulator's spread with and without the motion
  code.
- Not measured: anything on a device, text metrics over 200 cards, and the cost of a box redrawn each frame.

## How it is tested

| What | By |
|---|---|
| The engine's decisions, the records, easing values, the timing model | Rust tests in `crates/css-motion` and `crates/nucss-engine/tests/motion.rs`. |
| The Kotlin ports of the curves and the timing | Vectors that a Rust test writes (`crates/css-motion/tests/vectors`): curves within 1e-9, the spring within 1e-5, timing within 1e-12. |
| `interpolate-size` | The same values as Chrome with the animations held at set times (`conformance/css/paint-chrome.ts`). |
| What a host shows at fixed moments | The "Frozen" page and `scripts/motion-frozen.py`, on both platforms. |
| Keyframe animations in the cells of NitroUI's `List`, on a pushed screen and on a screen that was under another one: that they run, and where their clock says | `bench/harness/list-motion.harness.tsx`, on both platforms: the value on screen at several moments. |
| Everything else on screen | By eye, in recordings of the gallery's Motion page cut into frames. |

Not checked on screen on iOS: transitions of `transform-origin`, `perspective` and `outline-color`.
