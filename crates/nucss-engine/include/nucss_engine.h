#pragma once

// nucss's engine. It also defines every function of NitroUI's layout provider contract
// (NitroLayout/Layout.h) except NLNodeFromHandle and NLNullNode, which NitroUI's common library
// defines.

#ifdef __cplusplus
extern "C" {
#endif

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// The engine's version, a NUL-terminated string with static lifetime.
const char* nuc_engine_version(void);

// The node handles below are NitroUI's NLNodeRef (struct NLNode*).
struct NLNode;

// The element a node is, as CSS type selectors name it. None: one of NitroUI's own components.
typedef enum NUCElement {
  NUCElementNone = 0,
  NUCElementView = 1,
  NUCElementText = 2,
  NUCElementScrollView = 3,
  NUCElementImage = 4,
  NUCElementTextInput = 5,
  /** A scroll view's content view (NitroUI's ScrollViewContent): CSS's anonymous box of a scroll
      container. Selectors don't see it; it lays out the scroll view's children. */
  NUCElementScrollContent = 6,
} NUCElement;

// State bits a host switches on a node (nuc_node_set_states, nuc_node_set_state). :disabled, :enabled,
// :read-write and :focus-within are the engine's, from nuc_node_set_flags and the tree.
enum {
  NUCStatePressed = 1,
  NUCStateFocused = 2,
  NUCStateChecked = 4,
  NUCStateHover = 16,
};

// Loads the app's stylesheet (the bytes nuc-css writes). 0 on success, -1 if they are not one.
int32_t nuc_set_stylesheet(const uint8_t* bytes, size_t length);
// The color scheme: prefers-color-scheme and light-dark().
void nuc_set_dark(bool dark);
// What @media, viewport units, rem and env(safe-area-inset-*) read: the window in points, the
// color scheme, the user's text scale (1 = default) and the safe area insets.
void nuc_set_environment(float width, float height, bool dark, float text_scale,
                         float safe_top, float safe_right, float safe_bottom, float safe_left);

// The window: size in points, text scale, safe area. Leaves the color scheme. Lays out again on a change.
void nuc_set_window(float width, float height, float text_scale, float safe_top, float safe_right,
                    float safe_bottom, float safe_left);
// The native painter: paint(owner, records, length) gets a node's changed visual properties for the
// view that owns it; resized(owner) says a painted view got a new size; text_changed(owner) says a
// painted text's view built its text again (it marked its node dirty): the CSS text styles go back
// over it, before the next measurement.
void nuc_set_painter(void (*paint)(void* owner, const uint8_t* records, size_t length),
                     void (*resized)(void* owner), void (*text_changed)(void* owner));
// Every state bit the stylesheet's selectors name: which native observers views need.
uint8_t nuc_stylesheet_states(void);
// The state bits rules can read on a node with its element and classes now: its view needs native
// observers for these only.
uint8_t nuc_node_states(struct NLNode* node);
// Lays out every root again (after a change outside a React commit).
void nuc_relayout(void);

void nuc_node_set_element(struct NLNode* node, uint16_t element);
// `className`: UTF-8, `length` bytes, classes separated by white space.
void nuc_node_set_class_name(struct NLNode* node, const char* text, size_t length);
void nuc_node_set_states(struct NLNode* node, uint8_t states);
// Switches one state bit and lays out the node's tree again (for native observers of touches, pointer, focus).
void nuc_node_set_state(struct NLNode* node, uint8_t bit, bool on);
// The visual properties (CSS names, comma separated) the node's style prop sets: CSS leaves them.
void nuc_node_set_inline_paint(struct NLNode* node, const char* names, size_t length);
// Which fields the node's `layout` prop object has (bit numbers in src/style.rs `field`).
void nuc_node_set_inline_mask(struct NLNode* node, uint64_t mask);

/** A text's min-content width (its widest unbreakable run), which NitroUI's measure contract
    can't ask for; `callback(context)` gives it in points. NULL removes it (0 is used then). */
typedef float (*NUCMinContentCallback)(void* context);
void nuc_node_set_min_content(struct NLNode* node, void* context, NUCMinContentCallback callback);

// The native painter addressed by node, for a host whose frame owner is not the view (NitroUI on
// Android binds its own C++ object): paint(node, records, length) returns whether it found the
// node's view (false keeps the changes for the next solve); resized and text_changed as in
// nuc_set_painter. Replaces a painter registered with either function; a NULL hook removes it.
void nuc_set_node_painter(bool (*paint)(struct NLNode* node, const uint8_t* records, size_t length),
                          void (*resized)(struct NLNode* node), void (*text_changed)(struct NLNode* node));

// One item in a zero-copy paint batch (nuc_set_paint_batch / nuc_set_node_paint_batch).
// `target` is the frame owner (void*) for nuc_set_paint_batch, or the node (struct NLNode*) for
// nuc_set_node_paint_batch. When `records` is NULL and `length` is 0, the item is a `resized`
// notification for `target`; otherwise `records[..length]` are css-paint wire records valid only
// for the duration of the callback.
typedef struct NUCPaintItem {
  void* target;
  const uint8_t* records;
  size_t length;
} NUCPaintItem;

// Optional zero-copy batch paint hook for an owner-addressed painter (nuc_set_painter).
// Call after nuc_set_painter (no-op if no owner painter is registered). Replaces any previous
// batch hook; NULL disables batching and falls back to per-node `paint` and `resized`. Cleared
// when nuc_set_painter or nuc_set_node_painter replaces or removes the painter. The callback must
// not mutate the layout tree or re-enter NLSolve / NLApplyLayout.
void nuc_set_paint_batch(void (*paint_batch)(const NUCPaintItem* items, size_t count));

// Optional zero-copy batch paint hook for a node-addressed painter (nuc_set_node_painter).
// Call after nuc_set_node_painter (no-op if no node painter is registered). For each paint item
// (length > 0) whose view was not found, the callback writes its 0-based index into `out_missed`
// (up to `missed_cap`, which is always >= `count`) and returns the number of indices written (0
// when every item was painted). `resized` items (length == 0) are never missed. Replaces any
// previous batch hook; NULL disables batching. Cleared when the painter is replaced. The callback
// must not mutate the layout tree or re-enter NLSolve / NLApplyLayout.
void nuc_set_node_paint_batch(size_t (*paint_batch)(const NUCPaintItem* items, size_t count,
                                                    uint32_t* out_missed, size_t missed_cap));

// ---- Motion: CSS transitions and animations (docs/internals/MOTION.md) -------------------------------

// Motion events of a node, as bits: the mask of nuc_node_set_motion_events and the kind an
// animator's `event` hook gets. `name` there is the CSS property (transitions) or the
// animation's name.
enum {
  NUCMotionTransitionRun = 1,
  NUCMotionTransitionStart = 2,
  NUCMotionTransitionEnd = 4,
  NUCMotionTransitionCancel = 8,
  NUCMotionAnimationStart = 16,
  NUCMotionAnimationIteration = 32,
  NUCMotionAnimationEnd = 64,
  NUCMotionAnimationCancel = 128,
};

// The host's animator, for a host whose painter is nuc_set_painter's. Without one nothing
// animates: every change arrives as plain paint.
//   now()       seconds on a monotonic clock (iOS: CACurrentMediaTime)
//   motion()    a node's motion records (css-motion's wire: [kind:u8][length:u32][payload]…, a
//               kind the host doesn't know is skipped by its length) for the view that owns the
//               node, immediately before the paint batch they belong to
//   schedule()  the engine wants nuc_motion_tick: mode 0 no longer, 1 every display frame,
//               2 once in `delay` seconds
//   event()     a motion event of a node that listens (nuc_node_set_motion_events); may be NULL
// A NULL now, motion or schedule removes the animator.
void nuc_set_animator(double (*now)(void),
                      void (*motion)(void* owner, const uint8_t* records, size_t length),
                      void (*schedule)(uint8_t mode, double delay),
                      void (*event)(struct NLNode* node, uint8_t kind, const char* name, size_t length,
                                    double elapsed));
// The same for a host whose painter is nuc_set_node_painter's: motion(node, …) returns whether
// it found the node's view; false keeps the records, with their paint, for the next solve.
void nuc_set_node_animator(double (*now)(void),
                           bool (*motion)(struct NLNode* node, const uint8_t* records, size_t length),
                           void (*schedule)(uint8_t mode, double delay),
                           void (*event)(struct NLNode* node, uint8_t kind, const char* name,
                                         size_t length, double elapsed));
// The tick `schedule` asked for: `now` is the time of the frame being drawn, on now()'s clock.
void nuc_motion_tick(double now);
// prefers-reduced-motion (iOS: UIAccessibility.isReduceMotionEnabled). Lays out again when a
// media condition changed.
void nuc_set_reduced_motion(bool reduce);
// Which motion events (NUCMotionEvent bits) a node's component listens to; 0 by default.
void nuc_node_set_motion_events(struct NLNode* node, uint8_t mask);
// The function that receives the motion events of the nodes that listen, whatever animator is
// registered (the package's JS layer sets it on every platform). `name` is the CSS property of a
// transition or an animation's name, `elapsed` the event's elapsed time in seconds. Events are
// timed by the engine's clock and sent from nuc_motion_tick. NULL removes it.
void nuc_set_motion_listener(void (*event)(struct NLNode* node, uint8_t kind, const char* name,
                                           size_t length, double elapsed));

// ---- Values for JS (docs/JS-VALUES.md) ------------------------------------------------------

// What nuc_root_value found.
enum {
  NUCValueNone = 0,
  NUCValueColor = 1,
  NUCValueNumber = 2,
  NUCValueText = 3,
};
// The document root's value of the custom property `name` (UTF-8, `length` bytes): the values of a
// root node without className (`:root`, `*`, `@media` rules), as getComputedStyle(documentElement)
// gives them. Typed: a color in *rgba (0xRRGGBBAA sRGB; a role resolved now by the host's resolver),
// a <number> or a <length> in points in *number, or the computed value as CSS text in *text
// (NUL-terminated, *text_length bytes, valid until the next call). NUCValueNone: no value, or no
// stylesheet. Out pointers may be NULL.
int32_t nuc_root_value(const char* name, size_t length, uint32_t* rgba, double* number, const char** text,
                       size_t* text_length);
// prefers-color-scheme: dark, as the engine has it.
bool nuc_dark(void);
// The function called when the values JS reads may have changed (stylesheet, environment, or a host's
// nuc_values_changed): after the change, outside any layout. NULL removes it.
void nuc_set_values_listener(void (*changed)(void));
// A host's word that what a role resolves to changed without the engine knowing (iOS: the contrast
// setting, the tint; Android: a configuration change).
void nuc_values_changed(void);
// prefers-contrast: 0 no-preference, 1 more, 2 less (iOS: Increase Contrast is more). Lays out again
// when a media condition changed; tells the values listener.
void nuc_set_contrast(uint8_t contrast);
// The host's color resolver: a css-paint color value on the wire (a role, an expression of one, a color
// per appearance) under the current traits with the scheme `dark`, as 0xRRGGBBAA. NULL removes it.
void nuc_set_color_resolver(uint32_t (*resolve)(const uint8_t* value, size_t length, bool dark));
// A measured node's own measure function (the view's, e.g. NitroUI's label) under the given constraints, called
// directly: no reuse of earlier measurements, nothing remembered. For tests that check what a view's measure
// function gives (docs/internals/TAFFY-PERF.md). Modes as NitroUI's (0 undefined, 1 exactly, 2 at most). Returns false (and
// writes nothing) for a node without one.
bool nuc_node_measure(struct NLNode* node, float width, int32_t width_mode, float height, int32_t height_mode,
                      float* out_width, float* out_height);

// Flags from a node's component props (nuc_node_set_flags).
enum {
  // The element takes `disabled` (a View given the prop, a TextInput always): :enabled / :disabled apply.
  NUCFlagControl = 1,
  NUCFlagDisabled = 2,
  // A read-only TextInput (readOnly, editable={false}).
  NUCFlagReadOnly = 4,
  NUCFlagInert = 8,
  // Resolved `dir="auto"` directionality on a Text or TextInput (1 = RTL, 0 = LTR).
  NUCFlagAutoRtl = 16,
};
// Sets the node's flags: they decide :disabled, :enabled, :read-write / :read-only, the attributes
// [disabled], [readonly], [inert], and `dir="auto"` directionality.
void nuc_node_set_flags(struct NLNode* node, uint8_t flags);
// Sets a data-*, aria-*, role, or dir attribute (`name` UTF-8, `name_length` bytes, any ASCII case)
// to `value` (UTF-8, `value_length` bytes); a NULL value removes it. Other names are ignored.
void nuc_node_set_attribute(struct NLNode* node, const char* name, size_t name_length, const char* value,
                            size_t value_length);

// Sets the `display` of a node's `layout` prop (nucss's components; NitroUI's `layout` prop has none): 0 not
// set, 1 block, 2 flex, 3 grid, 4 none. An inline style: it beats the node's CSS but an `!important` declaration.
void nuc_node_set_display(struct NLNode* node, uint8_t display);

// The document root, the web's `document.documentElement`: give it classes and data-* / aria-* attributes with
// nuc_node_set_class_name and nuc_node_set_attribute. `:root` matches it alone, every tree's root is its child for
// selectors and inheritance (its custom properties, color and fonts reach every tree; `rem` is its font-size), and
// nuc_root_value reads it. A change of its classes or attributes styles and lays out every tree again and calls the
// values listener. Made with the first stylesheet (an empty one if none was loaded).
struct NLNode* nuc_document_root(void);

// The keys of the stylesheet's image table, in table order (a layer's image index), each ended by a 0 byte,
// written into `out` (at most `capacity` bytes). Returns the bytes the whole list takes: call again with a larger
// buffer when it is more than `capacity`.
size_t nuc_image_keys(uint8_t* out, size_t capacity);

// The paint the node painter found no view for (its paint returned false), handed to it again now, outside a solve:
// a host asks when such a view may have come into a window (a list's cell laid out ahead of a scroll, attached later
// with nothing to solve). A node still without a view keeps its paint. Nothing is laid out.
void nuc_deliver_held(void);

// A host's word that the fonts a family name resolves to changed after texts were styled (a face of the
// stylesheet's @font-face rules registered late, a font file replaced): every painted text of a laid-out tree
// gets its text styles again (the painter's text_changed), is measured again, and every root is laid out.
// Nothing when no painted text is laid out yet.
void nuc_fonts_changed(void);

// Styled runs inside a text (nested texts). A label draws one string: a nested text is a host instance of the
// package's run class, with a layout node like any view's that NitroUI's renderer links under its text's node
// (NLAppendChild), and no view on screen. nuc_node_set_element(node, NUCElementTextRun) says a node is such a run:
// an element for selectors and the cascade (CSS's `Text`, with classes, attributes and states as any node), and
// nothing for layout, frames and stacking — its text stays a measured leaf. The engine sends the text's painter the
// ranges of its string with the styles that differ there from the text's own (the style `-nuc-runs`, a `runs`
// value).
enum { NUCElementTextRun = 7 };

// A piece of a text's string that is inside a run: [start, end) in UTF-16 units, and the innermost run's node.
typedef struct NUCPiece {
  uint32_t start;
  uint32_t end;
  struct NLNode* run;
} NUCPiece;
// Says which pieces of a text's string are in which run (`count` pieces in string order; what is outside every run
// is left out). The text's class calls it whenever it assembled its string again.
void nuc_text_set_pieces(struct NLNode* text, const NUCPiece* pieces, size_t count);

// Says a text or a run can be pressed, with the id the press listener gets for it (never 0, never used for another
// element); 0: it can't be pressed.
void nuc_node_set_press(struct NLNode* node, uint32_t id);

// A run's inline style, from its component's props.
enum {
  // A color as 0xRRGGBBAA, a font size in pt, a font weight (1–1000).
  NUCRunColor = 2,
  NUCRunFontSize = 4,
  NUCRunFontWeight = 8,
};
// `flags` says which of the values are set. They beat the run's CSS but an `!important` declaration; 0 removes them.
void nuc_run_set_inline(struct NLNode* run, uint8_t flags, uint32_t rgba, float font_size, uint16_t font_weight);

typedef enum NUCTouchPhase {
  NUCTouchDown = 0,
  NUCTouchMove = 1,
  NUCTouchUp = 2,
  NUCTouchCancel = 3,
} NUCTouchPhase;
// A touch on a text with runs: `utf16_offset` is the character under it in the text's string (the string its class
// gave the label, before text-transform), -1 when it is on no character. The engine keeps :active on the runs
// around the character (down sets it; up, cancel and a move off them clear it) and calls the press listener when a
// press ends on an element that can be pressed: the innermost run around the character that can be, else the text
// itself when it can be. Returns whether a press is in progress for something that can be pressed (for NUCTouchUp:
// whether one was completed). Call it outside a layout.
bool nuc_text_touch(struct NLNode* text, int32_t utf16_offset, uint8_t phase);
// The function that receives presses: the pressed element's id and `false`. Also called with an id and `true` once
// the element with that id is gone, so its handler can be forgotten: from the next nuc_node_set_press or
// nuc_text_touch, never from a layout or a node's destruction. NULL removes it.
void nuc_set_press_listener(void (*pressed)(uint32_t id, bool gone));

// ---- State trackers (resynchronization on hot CSS updates and live nodes) --------------------

// Registers the host's state tracker addressed by frame owner (iOS): called outside a layout when
// a View matches :active or :hover rules and has not been tracked yet. Returns false when the
// host view is not available yet, keeping the node queued until nuc_deliver_held or the next
// solve. NULL removes it.
void nuc_set_state_tracker(bool (*track)(void* owner, struct NLNode* node, uint8_t states));
// Registers the host's state tracker addressed by node (Android): returns false when the view is
// not registered yet, keeping the node queued until nuc_deliver_held or the next solve. NULL
// removes it.
void nuc_set_node_state_tracker(bool (*track)(struct NLNode* node, uint8_t states));

// ---- Inline custom properties and per-node computed values -----------------------------------

// Sets or removes an inline custom property (`--*`, case-sensitive) on a node (including
// nuc_document_root()). NULL or length 0 removes the property. Returns true on success (including
// removal), false if the name does not start with `--` or the value fails CSS syntax parsing
// (leaving any previous value unchanged).
bool nuc_node_set_var(struct NLNode* node, const char* name, size_t name_length, const char* value,
                      size_t value_length);

// A live node's computed value of the custom property `name` (UTF-8, `length` bytes), using that
// node's own em, color-scheme, currentcolor and container units. Return codes and out pointers as
// nuc_root_value.
int32_t nuc_node_value(struct NLNode* node, const char* name, size_t length, uint32_t* rgba, double* number,
                       const char** text, size_t* text_length);

// Subscribes to changes of the custom property `name` on `node`. The listener registered with
// nuc_set_node_values_listener is notified only when the computed value actually changes, or with
// `gone = true` when the node is destroyed.
void nuc_node_watch_value(struct NLNode* node, const char* name, size_t length);

// Unsubscribes from changes of `name` on `node`. Safe to call after `node` has been destroyed.
void nuc_node_unwatch_value(struct NLNode* node, const char* name, size_t length);

// Registers the callback notified when a watched node's custom property changes (`gone = false`)
// or when a watched node is destroyed (`gone = true`, `name` empty). NULL removes it.
void nuc_set_node_values_listener(void (*changed)(struct NLNode* node, const char* name, size_t length, bool gone));

#ifdef __cplusplus
}
#endif
