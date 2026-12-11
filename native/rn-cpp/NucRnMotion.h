#pragma once

#include <atomic>
#include <cstdint>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <ReactCommon/CallInvoker.h>
#include <jsi/jsi.h>
#include <react/renderer/core/Props.h>
#include <react/renderer/core/ReactPrimitives.h>
#include <react/renderer/core/ShadowNode.h>

#include "NucRnRegistry.h"
#include "nucss_rn.h"

namespace nucss::rnlite {

struct VisualFrameUpdate {
  facebook::react::SurfaceId surfaceId{0};
  facebook::react::Tag tag{0};
  uint32_t componentKind{NUC_RN_KIND_VIEW};
  OwnedStylePatch patch;
  facebook::react::Props::Shared baselineProps;
  uint64_t effPresentVisual{0};
  uint64_t inlineVisual{0};
  uint64_t inlineLayout{0};
  uint64_t effChangedVisual{0};
  uint64_t effResetVisual{0};
  bool isFinalSync{false};
};

struct PendingMotionEvent {
  facebook::react::SurfaceId surfaceId{0};
  facebook::react::Tag tag{0};
  uint8_t kind{NUC_RN_MOTION_EVENT_NONE}; // 0 = unmount cleanup (tag==0 => whole surface)
  std::string name;
  double elapsedTime{0.0};
};

struct MotionMetricsSnapshot {
  uint32_t activeNodes{0};
  uint8_t wakeMode{NUC_RN_WAKE_OFF};
  uint64_t totalTicks{0};
  uint64_t visualFrames{0};
  uint64_t layoutFrames{0};
  uint64_t finalSyncs{0};
  uint64_t eventsDispatched{0};
};

// Platform ticker scheduler: mode = NUC_RN_WAKE_{OFF,EVERY_FRAME,ONCE}, delayMs >= 0,
// seq = monotonic sequence number for dropping out-of-order async main-thread updates.
using PlatformMotionSchedulerFn = std::function<void(uint8_t mode, double delayMs, uint64_t seq)>;

// Platform direct UI-thread visual batch applier.
// Any node whose native view cannot be updated directly is appended to `outFallbackNodes`
// so NucRnMotion falls back cleanly to ShadowTree::commit.
using PlatformVisualBatchApplierFn = std::function<bool(
    const std::vector<VisualFrameUpdate>& batch,
    std::vector<std::pair<facebook::react::SurfaceId, facebook::react::Tag>>& outFallbackNodes)>;

// Cross-platform C++20 motion frame-driver and Zero-UAF event dispatcher.
//
// Lock hierarchy:
//   Level 0: gLifecycleMutex (NucRnRuntime.cpp)
//   Level 1: NucRnRegistry::registryMutex_
//   Level 2 (strict leaf): NucRnMotion::motionStateMutex_
//
// Platform ticker, UI-thread applier, ShadowTree::commit, and CallInvoker::invokeAsync are
// NEVER invoked while holding any mutex. Zero jsi::Function / jsi::Object / jsi::Runtime*
// references are stored in C++.
class NucRnMotion {
 public:
  static NucRnMotion& instance();

  // Monotonic clock in milliseconds (shared epoch across willCommit and onFrame).
  static double nowMs() noexcept;

  void attachCallInvoker(std::shared_ptr<facebook::react::CallInvoker> invoker);
  void detach();
  void resetForNewSession(uint64_t seq = 0);

  void setPlatformScheduler(PlatformMotionSchedulerFn fn, uint64_t ownerId = 0);
  void setPlatformVisualApplier(PlatformVisualBatchApplierFn fn, uint64_t ownerId = 0);
  void clearPlatformHooksIfOwner(uint64_t ownerId);

  void setListenerActive(bool active) noexcept;

  // Allocates a monotonic schedule sequence number (call while holding registryMutex_ right when
  // computing a schedule so concurrent schedules apply in exact engine order).
  uint64_t nextScheduleSeq() noexcept;

  // Updates platform ticker on-demand from a NucRnMotionSchedule (strictly outside all locks).
  void updateSchedule(const NucRnMotionSchedule& schedule, uint64_t seq);

  // Advances active transitions, @keyframes, discrete holds, and due events on the UI/Main thread.
  void onFrame(double nowMs);

  // Enqueues a JS cleanup notification (kind == 0) when a node (tag > 0) or surface (tag == 0)
  // with motion event listeners unmounts.
  void enqueueCleanupEvent(facebook::react::SurfaceId surfaceId, facebook::react::Tag tag);

  // Registers or updates the motion event bitmask for a node (returns resolved {surfaceId, tag}).
  std::optional<std::pair<facebook::react::SurfaceId, facebook::react::Tag>> setNodeMotionEvents(
      facebook::react::Tag tag,
      facebook::react::SurfaceId surfaceId,
      const std::shared_ptr<const facebook::react::ShadowNode>& shadowNode,
      uint32_t eventMask);

  // Cancels active motion and marks skip_next_transition for view recycling (Variant 2A).
  bool resetMotion(
      facebook::react::Tag tag,
      std::optional<facebook::react::SurfaceId> surfaceId,
      const std::shared_ptr<const facebook::react::ShadowNode>& shadowNode,
      bool subtree);

  MotionMetricsSnapshot getMetrics() const;

 private:
  NucRnMotion() = default;

  void enqueueAndDispatchEvents(std::vector<PendingMotionEvent>&& events);
  void scheduleEventDispatch();
  void dispatchEventsOnJsThread(facebook::jsi::Runtime& rt, uint64_t expectedGeneration);

  // Level-2 leaf mutex: protects invoker, event queue, platform hooks, and schedule dedup state.
  mutable std::mutex motionStateMutex_;
  std::shared_ptr<facebook::react::CallInvoker> callInvoker_;
  PlatformMotionSchedulerFn schedulerFn_;
  uint64_t schedulerOwnerId_{0};
  PlatformVisualBatchApplierFn visualApplierFn_;
  uint64_t visualApplierOwnerId_{0};
  std::vector<PendingMotionEvent> pendingEvents_;
  uint8_t lastScheduledMode_{NUC_RN_WAKE_OFF};
  uint32_t lastActiveNodes_{0};
  uint64_t lastAppliedSeq_{0};

  std::atomic<uint64_t> scheduleSeq_{0};
  std::atomic<uint64_t> runtimeGeneration_{1};
  std::atomic<bool> listenerActive_{false};
  std::atomic<bool> dispatchPending_{false};

  std::atomic<uint64_t> totalTicks_{0};
  std::atomic<uint64_t> visualFrames_{0};
  std::atomic<uint64_t> layoutFrames_{0};
  std::atomic<uint64_t> finalSyncs_{0};
  std::atomic<uint64_t> eventsDispatched_{0};
};

} // namespace nucss::rnlite
