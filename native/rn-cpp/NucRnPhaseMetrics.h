#pragma once

#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>

#if defined(__ANDROID__)
#include <sys/system_properties.h>
#endif

#include "NucRnMotionStats.h"

namespace nucss::rnlite {

// Per-commit layout counters (`CssView` island measure / layout, foreign leaves, follow-up commits).
// Accumulated per thread while a commit is laid out and attached to that commit's
// `CommitMetricsSample` when the thread reaches its next commit boundary.
struct LayoutPhaseCounters {
  uint32_t measureCalls{0};
  uint32_t layoutCalls{0};
  double measureUs{0.0};
  double layoutUs{0.0};
  double rustUs{0.0};
  double applyFramesUs{0.0};
  // `measureForeignLeafFn` invocations that ran a foreign leaf's Yoga layout.
  uint32_t foreignLeafProbes{0};
  // Probes during which a nested `CssView` island answered with its re-entrancy fallback.
  uint32_t foreignLeafProbeReentrant{0};
  // Probes answered from `CssViewMeasureCache`.
  uint32_t foreignLeafCacheHits{0};
  // Foreign leaves laid out from a fresh clone in `applyChildrenFrames`.
  uint32_t foreignLeafReLayouts{0};
  // Foreign leaves laid out by re-running layout on the clone kept from a probe.
  uint32_t foreignLeafReuses{0};
  // Subtree walks of `computeSubtreeContentFingerprint` (one per visited foreign leaf).
  uint32_t fingerprintWalks{0};
  // Island-internal `CssView` children cloned / updated in place by `applyChildrenFrames`.
  uint32_t cssChildClones{0};
  uint32_t cssChildInPlace{0};
  // Follow-up commits scheduled by `@container` or nested-island convergence.
  uint32_t followUpCommitsScheduled{0};

  bool any() const noexcept {
    return measureCalls != 0 || layoutCalls != 0 || foreignLeafProbes != 0 ||
        foreignLeafCacheHits != 0 || foreignLeafReLayouts != 0 || foreignLeafReuses != 0 ||
        fingerprintWalks != 0 || cssChildClones != 0 || cssChildInPlace != 0 ||
        followUpCommitsScheduled != 0;
  }

  void add(const LayoutPhaseCounters& o) noexcept {
    measureCalls += o.measureCalls;
    layoutCalls += o.layoutCalls;
    measureUs += o.measureUs;
    layoutUs += o.layoutUs;
    rustUs += o.rustUs;
    applyFramesUs += o.applyFramesUs;
    foreignLeafProbes += o.foreignLeafProbes;
    foreignLeafProbeReentrant += o.foreignLeafProbeReentrant;
    foreignLeafCacheHits += o.foreignLeafCacheHits;
    foreignLeafReLayouts += o.foreignLeafReLayouts;
    foreignLeafReuses += o.foreignLeafReuses;
    fingerprintWalks += o.fingerprintWalks;
    cssChildClones += o.cssChildClones;
    cssChildInPlace += o.cssChildInPlace;
    followUpCommitsScheduled += o.followUpCommitsScheduled;
  }
};

// Adds `counters` to the sample of `commitIndex` in a ring ordered by ascending `commitIndex`.
// Returns false when the sample already left the ring (or `commitIndex` is 0).
template <typename Ring>
bool attachLayoutCountersToRing(
    Ring& ring,
    uint64_t commitIndex,
    const LayoutPhaseCounters& counters) noexcept {
  if (commitIndex == 0) {
    return false;
  }
  for (auto it = ring.rbegin(); it != ring.rend(); ++it) {
    if (it->commitIndex == commitIndex) {
      it->hasLayout = true;
      it->layout.add(counters);
      return true;
    }
    if (it->commitIndex < commitIndex) {
      return false;
    }
  }
  return false;
}

// Opt-in per-commit phase metrics. Disabled by default: every instrumentation site costs one
// relaxed atomic load. Enabled by the JSI `setPhaseMetrics(true)`, by `NucRnMotionStats`, by the
// `NUC_RN_PHASE_METRICS=1` environment variable, or on Android by the system property
// `debug.nucss.phase_metrics=1`.
class NucRnPhaseMetrics final {
 public:
  static NucRnPhaseMetrics& instance() noexcept {
    static NucRnPhaseMetrics sInstance;
    return sInstance;
  }

  bool isEnabled() const noexcept {
    return enabled_.load(std::memory_order_relaxed) || NucRnMotionStats::instance().isEnabled();
  }

  void setEnabled(bool enabled) noexcept {
    enabled_.store(enabled, std::memory_order_relaxed);
  }

  // Counters of the layout pass currently running on this thread.
  static LayoutPhaseCounters& local() noexcept {
    thread_local LayoutPhaseCounters counters;
    return counters;
  }

  // Commit whose layout the calling thread runs (set by the commit hook in `shadowTreeWillCommit`).
  static uint64_t& localCommitIndex() noexcept {
    thread_local uint64_t commitIndex = 0;
    return commitIndex;
  }

  // Returns and clears this thread's counters together with the commit they belong to.
  static LayoutPhaseCounters takeLocal(uint64_t& outCommitIndex) noexcept {
    LayoutPhaseCounters out = local();
    local() = LayoutPhaseCounters{};
    outCommitIndex = localCommitIndex();
    return out;
  }

  static std::string formatLayoutLine(uint64_t commitIndex, const LayoutPhaseCounters& c) {
    char buf[384];
    std::snprintf(
        buf,
        sizeof(buf),
        "[nucss-rn] layout #%llu measure=%u/%.1fus layout=%u/%.1fus rust=%.1fus apply=%.1fus "
        "leaf probes=%u reentrant=%u hits=%u relayouts=%u reuses=%u fingerprints=%u "
        "css clones=%u inplace=%u followups=%u",
        static_cast<unsigned long long>(commitIndex),
        c.measureCalls,
        c.measureUs,
        c.layoutCalls,
        c.layoutUs,
        c.rustUs,
        c.applyFramesUs,
        c.foreignLeafProbes,
        c.foreignLeafProbeReentrant,
        c.foreignLeafCacheHits,
        c.foreignLeafReLayouts,
        c.foreignLeafReuses,
        c.fingerprintWalks,
        c.cssChildClones,
        c.cssChildInPlace,
        c.followUpCommitsScheduled);
    return std::string(buf);
  }

 private:
  NucRnPhaseMetrics() noexcept {
    if (const char* env = std::getenv("NUC_RN_PHASE_METRICS"); env != nullptr && env[0] == '1') {
      enabled_.store(true, std::memory_order_relaxed);
    }
#if defined(__ANDROID__)
    char value[PROP_VALUE_MAX] = {0};
    if (__system_property_get("debug.nucss.phase_metrics", value) > 0 && value[0] == '1') {
      enabled_.store(true, std::memory_order_relaxed);
    }
#endif
  }

  std::atomic<bool> enabled_{false};
};

} // namespace nucss::rnlite
