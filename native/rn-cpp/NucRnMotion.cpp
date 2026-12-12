#include "NucRnCssViewLogic.h"
#include "NucRnMotion.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <unordered_set>

#include "NucRnMotionStats.h"
#include "NucRnPropsFastPath.h"
#include "NucRnRuntime.h"
#include "NucRnTargetRegistry.h"

namespace nucss::rnlite {

namespace {

using namespace facebook::react;

double steadyNowMs() noexcept {
  static const auto kEpoch = std::chrono::steady_clock::now();
  const auto now = std::chrono::steady_clock::now();
  const double ms =
      std::chrono::duration<double, std::milli>(now - kEpoch).count();
  static std::atomic<double> sLastMs{0.0};
  double prev = sLastMs.load(std::memory_order_relaxed);
  while (ms > prev && !sLastMs.compare_exchange_weak(prev, ms, std::memory_order_relaxed)) {
  }
  return std::max(ms, prev);
}

struct RawTickFrame {
  SurfaceId surfaceId{0};
  Tag tag{0};
  OwnedStylePatch patch;
  uint32_t frameFlags{0};
};

struct TickCollectContext {
  std::vector<RawTickFrame>* rawFrames{nullptr};
  std::vector<PendingMotionEvent>* events{nullptr};
};

// Strictly non-reentrant callback: copies raw patch bytes only and NEVER calls any `nuc_rn_*` API
// while Rust holds `&mut NucRnEngine` during `nuc_rn_motion_tick()`.
void motionFrameCallback(const NucRnStylePatch* patch, uint32_t frameFlags, void* ctx) {
  if (patch == nullptr || ctx == nullptr) {
    return;
  }
  auto* tc = static_cast<TickCollectContext*>(ctx);
  RawTickFrame raw;
  raw.surfaceId = patch->surface_id;
  raw.tag = patch->tag;
  raw.patch = OwnedStylePatch(*patch);
  raw.frameFlags = frameFlags;
  tc->rawFrames->push_back(std::move(raw));
}

void motionEventCallback(const NucRnMotionEvent* ev, void* ctx) {
  if (ev == nullptr || ctx == nullptr) {
    return;
  }
  auto* tc = static_cast<TickCollectContext*>(ctx);
  PendingMotionEvent out;
  out.surfaceId = ev->surface_id;
  out.tag = ev->tag;
  out.kind = ev->kind;
  if (ev->name != nullptr && ev->name_len > 0) {
    out.name.assign(ev->name, ev->name_len);
  }
  out.elapsedTime = ev->elapsed_time;
  tc->events->push_back(std::move(out));
}

} // namespace

NucRnMotion& NucRnMotion::instance() {
  static NucRnMotion sInstance;
  return sInstance;
}

double NucRnMotion::nowMs() noexcept {
  return steadyNowMs();
}

void NucRnMotion::attachCallInvoker(std::shared_ptr<CallInvoker> invoker) {
  std::shared_ptr<CallInvoker> oldInvoker;
  bool shouldFlush = false;
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    if (invoker && callInvoker_.get() == invoker.get()) {
      return;
    }
    const bool replacingExisting = (callInvoker_ != nullptr);
    runtimeGeneration_.fetch_add(1, std::memory_order_acq_rel);
    dispatchPending_.store(false, std::memory_order_seq_cst);
    if (replacingExisting) {
      listenerActive_.store(false, std::memory_order_seq_cst);
      pendingEvents_.clear();
    } else if (invoker != nullptr) {
      shouldFlush = !pendingEvents_.empty() && listenerActive_.load(std::memory_order_seq_cst);
    }
    oldInvoker = std::move(callInvoker_);
    callInvoker_ = std::move(invoker);
  }
  // Destroy previous invoker strictly outside motionStateMutex_.
  oldInvoker.reset();
  if (shouldFlush) {
    scheduleEventDispatch();
  }
}

void NucRnMotion::detach() {
  std::shared_ptr<CallInvoker> oldInvoker;
  PlatformMotionSchedulerFn scheduler;
  uint64_t detachSeq = 0;
  {
    // Respect lock hierarchy Level 1 (registryMutex_) -> Level 2 (motionStateMutex_)
    // so detachSeq is strictly ordered after any concurrent schedule computed under registryMutex_.
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> regLock(reg.mutex());
    detachSeq = nextScheduleSeq();
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    runtimeGeneration_.fetch_add(1, std::memory_order_acq_rel);
    listenerActive_.store(false, std::memory_order_seq_cst);
    dispatchPending_.store(false, std::memory_order_seq_cst);
    pendingEvents_.clear();
    lastScheduledMode_ = NUC_RN_WAKE_OFF;
    lastActiveNodes_ = 0;
    lastAppliedSeq_ = std::max(lastAppliedSeq_, detachSeq);
    oldInvoker = std::move(callInvoker_);
    scheduler = schedulerFn_;
  }
  oldInvoker.reset();
  // Always deliver OFF with detachSeq strictly outside all mutexes (never deduplicated).
  if (scheduler) {
    scheduler(NUC_RN_WAKE_OFF, 0.0, detachSeq);
  }
}

void NucRnMotion::resetForNewSession(uint64_t seq) {
  PlatformMotionSchedulerFn scheduler;
  const uint64_t resetSeq = (seq > 0) ? seq : nextScheduleSeq();
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    pendingEvents_.clear();
    dispatchPending_.store(false, std::memory_order_seq_cst);
    lastScheduledMode_ = NUC_RN_WAKE_OFF;
    lastActiveNodes_ = 0;
    lastAppliedSeq_ = std::max(lastAppliedSeq_, resetSeq);
    scheduler = schedulerFn_;
  }
  if (scheduler) {
    scheduler(NUC_RN_WAKE_OFF, 0.0, resetSeq);
  }
}

void NucRnMotion::setPlatformScheduler(PlatformMotionSchedulerFn fn, uint64_t ownerId) {
  std::lock_guard<std::mutex> lock(motionStateMutex_);
  schedulerFn_ = std::move(fn);
  schedulerOwnerId_ = ownerId;
  lastScheduledMode_ = NUC_RN_WAKE_OFF;
}

void NucRnMotion::setPlatformVisualApplier(PlatformVisualBatchApplierFn fn, uint64_t ownerId) {
  std::lock_guard<std::mutex> lock(motionStateMutex_);
  visualApplierFn_ = std::move(fn);
  visualApplierOwnerId_ = ownerId;
}

void NucRnMotion::clearPlatformHooksIfOwner(uint64_t ownerId) {
  if (ownerId == 0) {
    return;
  }
  PlatformMotionSchedulerFn oldScheduler;
  PlatformVisualBatchApplierFn oldApplier;
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    if (schedulerOwnerId_ == ownerId) {
      oldScheduler = std::move(schedulerFn_);
      schedulerOwnerId_ = 0;
      lastScheduledMode_ = NUC_RN_WAKE_OFF;
    }
    if (visualApplierOwnerId_ == ownerId) {
      oldApplier = std::move(visualApplierFn_);
      visualApplierOwnerId_ = 0;
    }
  }
  // Destroy std::function captures strictly outside motionStateMutex_.
  oldScheduler = nullptr;
  oldApplier = nullptr;
}

uint64_t NucRnMotion::nextScheduleSeq() noexcept {
  return scheduleSeq_.fetch_add(1, std::memory_order_acq_rel) + 1;
}

void NucRnMotion::setListenerActive(bool active) noexcept {
  listenerActive_.store(active, std::memory_order_seq_cst);
  if (!active) {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    pendingEvents_.clear();
    dispatchPending_.store(false, std::memory_order_seq_cst);
  } else {
    bool hasPending = false;
    {
      std::lock_guard<std::mutex> lock(motionStateMutex_);
      hasPending = !pendingEvents_.empty();
    }
    if (hasPending) {
      scheduleEventDispatch();
    }
  }
}

void NucRnMotion::updateSchedule(const NucRnMotionSchedule& schedule, uint64_t seq) {
  PlatformMotionSchedulerFn scheduler;
  bool shouldInvoke = false;
  const uint8_t mode = schedule.mode;
  const double delayMs = (mode == NUC_RN_WAKE_ONCE && std::isfinite(schedule.delay_ms))
                             ? std::max(0.0, schedule.delay_ms)
                             : 0.0;
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    if (seq < lastAppliedSeq_) {
      return;
    }
    lastAppliedSeq_ = seq;
    lastActiveNodes_ = schedule.active_nodes;
    // Never drop EVERY_FRAME or ONCE (both platform drivers are idempotent and sequence-guarded);
    // only skip redundant OFF -> OFF transitions.
    if (mode != NUC_RN_WAKE_OFF || lastScheduledMode_ != NUC_RN_WAKE_OFF) {
      lastScheduledMode_ = mode;
      scheduler = schedulerFn_;
      shouldInvoke = static_cast<bool>(scheduler);
    }
  }
  if (shouldInvoke && scheduler) {
    scheduler(mode, delayMs, seq);
  }
}

void NucRnMotion::onFrame(double nowMsVal) {
  try {
    const double tsMs = std::max(nowMsVal, nowMs());
    totalTicks_.fetch_add(1, std::memory_order_relaxed);

    std::vector<RawTickFrame> rawFrames;
    std::vector<VisualFrameUpdate> visualBatch;
    std::unordered_set<SurfaceId> commitSurfaces;
    std::vector<PendingMotionEvent> events;
    NucRnMotionSchedule nextSchedule{};
    nextSchedule.struct_size = sizeof(NucRnMotionSchedule);
    uint64_t tickScheduleSeq = 0;

    const auto targetTable = NucRnTargetRegistry::instance().snapshot();

    const bool statsOn = NucRnMotionStats::instance().isEnabled();
    const double tickStartUs = statsOn ? NucRnMotionStats::steadyNowUs() : 0.0;
    {
      auto& reg = NucRnRegistry::instance();
      std::lock_guard<std::mutex> lock(reg.mutex());

      TickCollectContext tc;
      tc.rawFrames = &rawFrames;
      tc.events = &events;

      auto* eng = reg.engineLocked();
      nuc_rn_motion_tick(
          eng,
          tsMs,
          motionFrameCallback,
          &tc,
          motionEventCallback,
          &tc,
          &nextSchedule);
      tickScheduleSeq = nextScheduleSeq();

      // Post-process raw frames AFTER nuc_rn_motion_tick() returns (Rust `&mut NucRnEngine`
      // is released, so calling nuc_rn_get_important_masks() here is 100% safe and non-reentrant).
      uint64_t visualCount = 0;
      uint64_t layoutCount = 0;
      uint64_t finalSyncCount = 0;

      for (auto& raw : rawFrames) {
        const SurfaceId surfaceId = raw.surfaceId;
        const Tag tag = raw.tag;
        const uint32_t frameFlags = raw.frameFlags;
        const NucRnStylePatch& patch = raw.patch.patch;

        auto sIt = reg.surfaces_.find(surfaceId);
        if (sIt == reg.surfaces_.end()) {
          continue;
        }
        auto& surface = sIt->second;
        auto nIt = surface.committedNodes.find(tag);
        if (nIt == surface.committedNodes.end()) {
          surface.pendingReapplyTags.insert(tag);
          commitSurfaces.insert(surfaceId);
          layoutCount++;
          continue;
        }

        const auto& nodeState = nIt->second;
        const auto& inlineMasks =
            nodeState.meta ? nodeState.meta->inlineMasks : emptyNodeMeta()->inlineMasks;

        uint64_t impLayout = 0;
        uint64_t impVisual = 0;
        uint64_t impText = 0;
        if ((patch.flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT) != 0) {
          NucRnImportantMasks im{};
          im.struct_size = sizeof(NucRnImportantMasks);
          if (nuc_rn_get_important_masks(eng, surfaceId, tag, &im) > 0) {
            impLayout = im.layout_mask;
            impVisual = im.visual_mask;
            impText = im.text_mask;
          }
        }

        const uint64_t blockedLayout = inlineMasks.layoutMask & ~impLayout;
        const uint64_t blockedVisual = inlineMasks.visualMask & ~impVisual;
        const uint64_t blockedText = inlineMasks.textMask & ~impText;

        const uint64_t effChangedLayout = patch.changed_layout_mask & ~blockedLayout;
        const uint64_t effResetLayout = patch.reset_layout_mask & ~blockedLayout;
        const uint64_t effPresentVisual = patch.present_visual_mask & ~blockedVisual;
        const uint64_t effChangedVisual = patch.changed_visual_mask & ~blockedVisual;
        const uint64_t effResetVisual = patch.reset_visual_mask & ~blockedVisual;
        const uint64_t effChangedText = patch.changed_text_mask & ~blockedText;
        const uint64_t effResetText = patch.reset_text_mask & ~blockedText;

        const bool isFinalSync = (frameFlags & NUC_RN_MOTION_FRAME_FINAL_SYNC) != 0;
#ifdef NUC_RN_FULL
        const bool isCssViewPaint =
            ((frameFlags & NUC_RN_MOTION_FRAME_CSS_VIEW_PAINT) != 0) &&
            ((nuc_rn_capabilities() & NUC_RN_CAP_FULL) != 0u);
        const bool isCssViewLayout =
            ((frameFlags & NUC_RN_MOTION_FRAME_CSS_VIEW_LAYOUT) != 0) &&
            ((nuc_rn_capabilities() & NUC_RN_CAP_FULL) != 0u);
        const bool isCssViewNode = (nodeState.componentKind == NUC_RN_KIND_CSS_VIEW);
#else
        constexpr bool isCssViewPaint = false;
        constexpr bool isCssViewLayout = false;
        constexpr bool isCssViewNode = false;
#endif
        const bool hasLayoutOrText =
            (effChangedLayout | effResetLayout | effChangedText | effResetText) != 0;
        const bool hasVisual = (effChangedVisual | effResetVisual) != 0;

        if (!hasLayoutOrText && !hasVisual && !isFinalSync && !isCssViewPaint && !isCssViewLayout) {
          continue;
        }

#ifdef NUC_RN_FULL
        if (isCssViewNode && isCssViewLayout && !isCssViewPaint && !isFinalSync) {
          surface.pendingLayoutDirtyTags.mark(tag);
          commitSurfaces.insert(surfaceId);
          layoutCount++;
          continue;
        }
#endif

        const TargetRule* rule =
            targetTable != nullptr
                ? NucRnTargetRegistry::findRule(*targetTable, nodeState.componentName.c_str())
                : nullptr;
        const bool isCustomTarget =
            rule != nullptr &&
            (rule->isCustom || !rule->mappings.empty() || rule->flags != kTargetFlagNone);
        const bool visualCoveredByFastPath =
            ((effChangedVisual | effResetVisual) & ~kMotionVisualFastPathMask) == 0;
        const bool canDirectVisual =
            !isCssViewPaint &&
            !isCssViewNode &&
            ((frameFlags & NUC_RN_MOTION_FRAME_VISUAL_ONLY) != 0) &&
            !isCustomTarget &&
            !hasLayoutOrText &&
            visualCoveredByFastPath &&
            nodeState.baselineProps != nullptr;

        if (canDirectVisual) {
          VisualFrameUpdate upd;
          upd.surfaceId = surfaceId;
          upd.tag = tag;
          upd.componentKind = nodeState.componentKind;
          upd.patch = std::move(raw.patch);
          upd.baselineProps = nodeState.baselineProps;
          upd.effPresentVisual = effPresentVisual;
          upd.inlineVisual = blockedVisual;
          upd.inlineLayout = blockedLayout;
          upd.effChangedVisual = effChangedVisual;
          upd.effResetVisual = effResetVisual;
          upd.isFinalSync = isFinalSync;
          visualBatch.push_back(std::move(upd));
          visualCount++;
        } else {
          surface.pendingReapplyTags.insert(tag);
          commitSurfaces.insert(surfaceId);
          layoutCount++;
        }

        if (isFinalSync) {
          // Always sync final ShadowTree state alongside direct UI update (ensures reversing
          // 1.0 -> 0.5 -> 1.0 updates [view props] even if prevShadow == finalShadow).
          surface.pendingReapplyTags.insert(tag);
          commitSurfaces.insert(surfaceId);
          finalSyncCount++;
        }
      }

      if (visualCount > 0) {
        visualFrames_.fetch_add(visualCount, std::memory_order_relaxed);
      }
      if (layoutCount > 0) {
        layoutFrames_.fetch_add(layoutCount, std::memory_order_relaxed);
      }
      if (finalSyncCount > 0) {
        finalSyncs_.fetch_add(finalSyncCount, std::memory_order_relaxed);
      }
    }
    if (statsOn) {
      NucRnMotionStats::instance().recordTickUs(NucRnMotionStats::steadyNowUs() - tickStartUs);
    }

    // Strictly OUTSIDE registryMutex_ and all other locks:
    updateSchedule(nextSchedule, tickScheduleSeq);

    if (!visualBatch.empty()) {
      PlatformVisualBatchApplierFn applier;
      {
        std::lock_guard<std::mutex> lock(motionStateMutex_);
        applier = visualApplierFn_;
      }
      std::vector<std::pair<SurfaceId, Tag>> fallbackNodes;
      if (applier) {
        applier(visualBatch, fallbackNodes);
      } else {
        for (const auto& u : visualBatch) {
          fallbackNodes.emplace_back(u.surfaceId, u.tag);
        }
      }
      if (!fallbackNodes.empty()) {
        auto& reg = NucRnRegistry::instance();
        std::lock_guard<std::mutex> lock(reg.mutex());
        for (const auto& [sid, tag] : fallbackNodes) {
          auto sIt = reg.surfaces_.find(sid);
          if (sIt != reg.surfaces_.end()) {
            sIt->second.pendingReapplyTags.insert(tag);
            commitSurfaces.insert(sid);
          }
        }
      }
    }

    if (!commitSurfaces.empty()) {
      const double commitStartUs = statsOn ? NucRnMotionStats::steadyNowUs() : 0.0;
      for (SurfaceId sid : commitSurfaces) {
        NucRnRuntime::commitSurface(sid);
      }
      if (statsOn) {
        NucRnMotionStats::instance().recordCommitSurfaceUs(
            NucRnMotionStats::steadyNowUs() - commitStartUs);
      }
    }

    if (!events.empty()) {
      enqueueAndDispatchEvents(std::move(events));
    }
  } catch (const std::exception& e) {
    NucRnRuntime::logLine(std::string("[nucss-rn] motion onFrame exception: ") + e.what());
  } catch (...) {
    NucRnRuntime::logLine("[nucss-rn] motion onFrame unknown exception");
  }
}

void NucRnMotion::enqueueCleanupEvent(SurfaceId surfaceId, Tag tag) {
  if (!listenerActive_.load(std::memory_order_seq_cst)) {
    return;
  }
  PendingMotionEvent ev;
  ev.surfaceId = surfaceId;
  ev.tag = tag;
  ev.kind = NUC_RN_MOTION_EVENT_NONE;
  ev.elapsedTime = 0.0;
  std::vector<PendingMotionEvent> batch;
  batch.push_back(std::move(ev));
  enqueueAndDispatchEvents(std::move(batch));
}

std::optional<std::pair<SurfaceId, Tag>> NucRnMotion::setNodeMotionEvents(
    Tag tag,
    SurfaceId surfaceId,
    const std::shared_ptr<const ShadowNode>& shadowNode,
    uint32_t eventMask) {
  if (shadowNode) {
    tag = shadowNode->getTag();
    surfaceId = shadowNode->getSurfaceId();
  }
  if (tag <= 0) {
    return std::nullopt;
  }
  const uint32_t mask = eventMask & 0xFFu;
  NucRnMotionSchedule sched{};
  sched.struct_size = sizeof(NucRnMotionSchedule);
  uint64_t schedSeq = 0;
  bool updateSched = false;
  std::vector<Tag> expiredTags;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    if (mask != 0) {
      auto& surface = reg.surfaces_[surfaceId];
      // Opportunistic sweep of expired uncommitted speculative entries.
      if (surface.motionEventMasks.size() > 64) {
        for (auto it = surface.motionEventMasks.begin(); it != surface.motionEventMasks.end();) {
          if (it->second.hasShadowNode && it->second.nodeWeak.expired() &&
              surface.committedNodes.find(it->first) == surface.committedNodes.end()) {
            expiredTags.push_back(it->first);
            it = surface.motionEventMasks.erase(it);
          } else {
            ++it;
          }
        }
      }
      const bool alreadyCommitted =
          surface.committedNodes.find(tag) != surface.committedNodes.end();
      surface.motionEventMasks[tag] = MotionEventMaskEntry{
          .mask = mask,
          .nodeWeak = alreadyCommitted ? std::weak_ptr<const ShadowNode>{} : shadowNode,
          .hasShadowNode = (!alreadyCommitted && shadowNode != nullptr),
      };
    } else {
      // Never allocate a zombie SurfaceState for mask == 0.
      auto sIt = reg.surfaces_.find(surfaceId);
      if (sIt != reg.surfaces_.end()) {
        sIt->second.motionEventMasks.erase(tag);
      }
    }
    auto* eng = reg.engineLocked();
    if (nuc_rn_node_set_motion_events(eng, surfaceId, tag, mask) > 0) {
      nuc_rn_motion_get_schedule(eng, nowMs(), &sched);
      schedSeq = nextScheduleSeq();
      updateSched = true;
    }
  }
  if (updateSched) {
    updateSchedule(sched, schedSeq);
  }
  for (Tag expiredTag : expiredTags) {
    enqueueCleanupEvent(surfaceId, expiredTag);
  }
  return std::make_pair(surfaceId, tag);
}

bool NucRnMotion::resetMotion(
    Tag tag,
    std::optional<SurfaceId> surfaceId,
    const std::shared_ptr<const ShadowNode>& shadowNode,
    bool subtree) {
  SurfaceId resolvedSurface = surfaceId.value_or(-1);
  if (shadowNode) {
    tag = shadowNode->getTag();
    resolvedSurface = shadowNode->getSurfaceId();
  }
  if (tag <= 0) {
    return false;
  }

  bool resetOk = false;
  bool shouldCommit = false;
  NucRnMotionSchedule sched{};
  sched.struct_size = sizeof(NucRnMotionSchedule);
  uint64_t schedSeq = 0;

  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());

    if (resolvedSurface < 0) {
      for (const auto& [sid, surf] : reg.surfaces_) {
        if (surf.committedNodes.find(tag) != surf.committedNodes.end()) {
          resolvedSurface = sid;
          break;
        }
      }
    }
    if (resolvedSurface < 0) {
      return false;
    }

    auto* eng = reg.engineLocked();
    nuc_rn_set_now_ms(eng, nowMs());
    const uint32_t flags = subtree ? NUC_RN_RESET_MOTION_SUBTREE : 0u;
    const int32_t count = nuc_rn_node_reset_motion(eng, resolvedSurface, tag, flags);
    if (count > 0) {
      resetOk = true;
      auto sIt = reg.surfaces_.find(resolvedSurface);
      if (sIt != reg.surfaces_.end()) {
        sIt->second.needsEngineCommit = true;
        if (subtree) {
          collectSubtreeTags(tag, sIt->second.committedNodes, sIt->second.pendingReapplyTags);
        } else {
          sIt->second.pendingReapplyTags.insert(tag);
        }
        sIt->second.engineEpoch++;
        shouldCommit = true;
      }
      nuc_rn_motion_get_schedule(eng, nowMs(), &sched);
      schedSeq = nextScheduleSeq();
    }
  }

  if (resetOk) {
    updateSchedule(sched, schedSeq);
    if (shouldCommit) {
      NucRnRuntime::commitSurface(resolvedSurface);
    }
  }
  return resetOk;
}

MotionMetricsSnapshot NucRnMotion::getMetrics() const {
  MotionMetricsSnapshot out{};
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    out.activeNodes = lastActiveNodes_;
    out.wakeMode = lastScheduledMode_;
  }
  out.totalTicks = totalTicks_.load(std::memory_order_relaxed);
  out.visualFrames = visualFrames_.load(std::memory_order_relaxed);
  out.layoutFrames = layoutFrames_.load(std::memory_order_relaxed);
  out.finalSyncs = finalSyncs_.load(std::memory_order_relaxed);
  out.eventsDispatched = eventsDispatched_.load(std::memory_order_relaxed);
  return out;
}

void NucRnMotion::enqueueAndDispatchEvents(std::vector<PendingMotionEvent>&& events) {
  if (events.empty() || !listenerActive_.load(std::memory_order_seq_cst)) {
    return;
  }
  bool overflowed = false;
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    if (pendingEvents_.size() < 4096) {
      pendingEvents_.insert(
          pendingEvents_.end(),
          std::make_move_iterator(events.begin()),
          std::make_move_iterator(events.end()));
    } else {
      overflowed = true;
    }
  }
  if (overflowed) {
    NucRnRuntime::logLine(
        "[nucss-rn] warning: motion event queue reached 4096 limit; dropping events");
  }
  scheduleEventDispatch();
}

void NucRnMotion::scheduleEventDispatch() {
  if (!listenerActive_.load(std::memory_order_seq_cst)) {
    return;
  }
  if (dispatchPending_.exchange(true, std::memory_order_seq_cst)) {
    return;
  }

  std::shared_ptr<CallInvoker> invoker;
  uint64_t generation = 0;
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    invoker = callInvoker_;
    generation = runtimeGeneration_.load(std::memory_order_acquire);
  }

  if (!invoker) {
    dispatchPending_.store(false, std::memory_order_seq_cst);
    return;
  }

  // Strictly outside motionStateMutex_; Zero-UAF via runtimeGeneration_.
  invoker->invokeAsync([generation](facebook::jsi::Runtime& rt) {
    NucRnMotion::instance().dispatchEventsOnJsThread(rt, generation);
  });
}

void NucRnMotion::dispatchEventsOnJsThread(
    facebook::jsi::Runtime& rt,
    uint64_t expectedGeneration) {
  if (expectedGeneration != runtimeGeneration_.load(std::memory_order_acquire)) {
    return;
  }

  std::vector<PendingMotionEvent> batch;
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    batch.swap(pendingEvents_);
    dispatchPending_.store(false, std::memory_order_seq_cst);
  }

  if (batch.empty() || !listenerActive_.load(std::memory_order_seq_cst)) {
    return;
  }

  try {
    facebook::jsi::Object global = rt.global();
    facebook::jsi::Value cbVal = global.getProperty(rt, "__nucRnMotionEventsCallback");
    if (!cbVal.isObject()) {
      return;
    }
    facebook::jsi::Object cbObj = cbVal.asObject(rt);
    if (!cbObj.isFunction(rt)) {
      return;
    }

    facebook::jsi::Array arr(rt, batch.size());
    for (size_t i = 0; i < batch.size(); ++i) {
      const auto& ev = batch[i];
      facebook::jsi::Object obj(rt);
      obj.setProperty(rt, "surfaceId", static_cast<double>(ev.surfaceId));
      obj.setProperty(rt, "tag", static_cast<double>(ev.tag));
      obj.setProperty(rt, "kind", static_cast<double>(ev.kind));
      if (!ev.name.empty()) {
        obj.setProperty(rt, "name", facebook::jsi::String::createFromUtf8(rt, ev.name));
      }
      obj.setProperty(rt, "elapsedTime", ev.elapsedTime);
      arr.setValueAtIndex(rt, i, std::move(obj));
    }

    eventsDispatched_.fetch_add(batch.size(), std::memory_order_relaxed);
    cbObj.asFunction(rt).call(rt, arr);
  } catch (const std::exception& e) {
    NucRnRuntime::logLine(
        std::string("[nucss-rn] motion event JS dispatch exception: ") + e.what());
  } catch (...) {
    NucRnRuntime::logLine("[nucss-rn] motion event JS dispatch unknown exception");
  }

  // If new events arrived while dispatching, re-schedule cleanly.
  bool more = false;
  {
    std::lock_guard<std::mutex> lock(motionStateMutex_);
    more = !pendingEvents_.empty();
  }
  if (more) {
    scheduleEventDispatch();
  }
}

} // namespace nucss::rnlite
