#include "NucRnEventListener.h"

#include <atomic>
#include <mutex>
#include <unordered_set>
#include <vector>

#include <react/renderer/core/RawEvent.h>
#include <react/renderer/core/ShadowNodeFamily.h>

#include "NucRnRegistry.h"
#include "NucRnRuntime.h"

namespace nucss::rnlite {

namespace {

using namespace facebook::react;

enum class PendingStateEventKind : uint8_t {
  TouchStart,
  TouchEnd,
  Focus,
  Blur,
  HoverEnter,
  HoverLeave,
  SwitchChange,
};

struct PendingStateEvent {
  PendingStateEventKind kind;
  SurfaceId surfaceId{0};
  Tag tag{0};
};

// Level-2 leaf mutex: never acquires any other mutex or invokes RN APIs.
std::mutex gEventQueueMutex;
std::vector<PendingStateEvent> gEventQueue;
std::atomic<bool> gDrainScheduled{false};
std::atomic<SurfaceId> gLastHoveredSurfaceId{-1};
std::atomic<Tag> gLastHoveredLeafTag{0};

void drainQueuedEvents() {
  std::vector<PendingStateEvent> batch;
  {
    std::lock_guard<std::mutex> lock(gEventQueueMutex);
    batch.swap(gEventQueue);
    gDrainScheduled.store(false, std::memory_order_release);
  }
  if (batch.empty()) {
    return;
  }

  std::unordered_set<SurfaceId> dirtySurfaces;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    for (const auto& ev : batch) {
      bool changed = false;
      switch (ev.kind) {
        case PendingStateEventKind::TouchStart:
          changed = reg.setActivePathLocked(ev.surfaceId, ev.tag, true);
          break;
        case PendingStateEventKind::TouchEnd:
          changed = reg.clearActiveSurfaceLocked(ev.surfaceId);
          break;
        case PendingStateEventKind::Focus:
          changed = reg.setFocusedNodeLocked(ev.surfaceId, 0, ev.tag);
          break;
        case PendingStateEventKind::Blur:
          changed = reg.setFocusedNodeLocked(ev.surfaceId, ev.tag, 0);
          break;
        case PendingStateEventKind::HoverEnter:
          changed = reg.setHoverPathLocked(ev.surfaceId, ev.tag, true);
          break;
        case PendingStateEventKind::HoverLeave:
          changed = reg.setHoverPathLocked(ev.surfaceId, ev.tag, false);
          break;
        case PendingStateEventKind::SwitchChange:
          changed = reg.toggleCheckedIfSwitchWithHandlerLocked(ev.surfaceId, ev.tag);
          break;
      }
      if (changed) {
        dirtySurfaces.insert(ev.surfaceId);
      }
    }
  }

  // Trigger at most one ShadowTree::commit per affected surface, completely OUTSIDE all locks.
  for (SurfaceId sid : dirtySurfaces) {
    NucRnRuntime::commitSurface(sid);
  }
}

} // namespace

void resetNucRnEventQueue() {
  std::lock_guard<std::mutex> lock(gEventQueueMutex);
  gEventQueue.clear();
  gDrainScheduled.store(false, std::memory_order_release);
  gLastHoveredSurfaceId.store(-1, std::memory_order_relaxed);
  gLastHoveredLeafTag.store(0, std::memory_order_relaxed);
}

std::shared_ptr<const EventListener> createNucRnEventListener() {
  return std::make_shared<EventListener>([](const RawEvent& event) -> bool {
    // Lock-free fast exit when the active stylesheet watches no interactive states.
    const uint32_t watched = NucRnRegistry::instance().sheetWatchedStates();
    const bool watchActive = (watched & NUC_RN_STATE_ACTIVE) != 0;
    const bool watchFocus =
        (watched & (NUC_RN_STATE_FOCUS | NUC_RN_STATE_FOCUS_WITHIN)) != 0;
    const bool watchHover = (watched & NUC_RN_STATE_HOVER) != 0;
    const bool watchChecked = (watched & NUC_RN_STATE_CHECKED) != 0;
    if (!watchActive && !watchFocus && !watchHover && !watchChecked) {
      return false;
    }

    const auto& type = event.type;
    PendingStateEventKind kind;
    bool isHoverMove = false;
    if (watchActive && (type == "topTouchStart" || type == "touchStart")) {
      kind = PendingStateEventKind::TouchStart;
    } else if (
        watchActive &&
        (type == "topTouchEnd" || type == "touchEnd" || type == "topTouchCancel" ||
         type == "touchCancel")) {
      kind = PendingStateEventKind::TouchEnd;
    } else if (watchFocus && (type == "topFocus" || type == "focus")) {
      kind = PendingStateEventKind::Focus;
    } else if (watchFocus && (type == "topBlur" || type == "blur")) {
      kind = PendingStateEventKind::Blur;
    } else if (watchHover && (type == "topPointerEnter" || type == "pointerEnter")) {
      kind = PendingStateEventKind::HoverEnter;
    } else if (watchHover && (type == "topPointerMove" || type == "pointerMove")) {
      kind = PendingStateEventKind::HoverEnter;
      isHoverMove = true;
    } else if (watchHover && (type == "topPointerLeave" || type == "pointerLeave")) {
      kind = PendingStateEventKind::HoverLeave;
    } else if (watchChecked && (type == "topChange" || type == "change")) {
      kind = PendingStateEventKind::SwitchChange;
    } else {
      return false;
    }

    auto family = event.shadowNodeFamily.lock();
    if (!family) {
      return false;
    }

    const SurfaceId sid = family->getSurfaceId();
    const Tag tag = family->getTag();

    if (kind == PendingStateEventKind::HoverEnter) {
      const Tag prevTag = gLastHoveredLeafTag.load(std::memory_order_relaxed);
      const SurfaceId prevSid = gLastHoveredSurfaceId.load(std::memory_order_relaxed);
      if (isHoverMove && prevTag == tag && prevSid == sid) {
        return false;
      }
      gLastHoveredSurfaceId.store(sid, std::memory_order_relaxed);
      gLastHoveredLeafTag.store(tag, std::memory_order_relaxed);
    } else if (kind == PendingStateEventKind::HoverLeave) {
      if (gLastHoveredSurfaceId.load(std::memory_order_relaxed) == sid &&
          gLastHoveredLeafTag.load(std::memory_order_relaxed) == tag) {
        gLastHoveredSurfaceId.store(-1, std::memory_order_relaxed);
        gLastHoveredLeafTag.store(0, std::memory_order_relaxed);
      }
    }

    const PendingStateEvent ev{
        .kind = kind,
        .surfaceId = sid,
        .tag = tag,
    };

    bool shouldSchedule = false;
    {
      std::lock_guard<std::mutex> lock(gEventQueueMutex);
      gEventQueue.push_back(ev);
      if (!gDrainScheduled.exchange(true, std::memory_order_acq_rel)) {
        shouldSchedule = true;
      }
    }

    if (shouldSchedule) {
      NucRnRuntime::dispatchMain(&drainQueuedEvents);
    }

    // Always passive: never blocks Pressable, RNGH, or JS responders.
    return false;
  });
}

} // namespace nucss::rnlite
