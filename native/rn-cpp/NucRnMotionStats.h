#pragma once

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <mutex>
#include <string>
#include <vector>

namespace nucss::rnlite {

// Opt-in per-frame motion telemetry collector enabled via `-NucRnMotionStats YES` on iOS
// (or explicitly via `setEnabled(true)` in tests). When disabled, every instrumentation site
// executes a single relaxed atomic load and returns immediately.
struct MotionFrameSample {
  double frameDtMs{0.0};
  double totalOnFrameUs{0.0};
  double tickUs{0.0};
  double commitSurfaceUs{0.0};
  double commitHookUs{0.0};
  double commitWalkUs{0.0};
  double commitEngineUs{0.0};
  double commitCloneUs{0.0};
  double measureUs{0.0};
  double measureRustUs{0.0};
  double layoutUs{0.0};
  double layoutRustUs{0.0};
  double applyFramesUs{0.0};
  double mountUs{0.0};

  uint32_t propsCloned{0};
  uint32_t commitOsLogs{0};
  uint32_t measureCalls{0};
  uint32_t layoutCalls{0};
  uint32_t foreignLeafMeasures{0};
  uint32_t foreignLeafReLayouts{0};
  uint32_t stateUpdates{0};
  uint32_t paintApplies{0};
  uint32_t layoutMetricUpdates{0};
  uint32_t reconcileHostLayerCalls{0};
};

struct MotionMetricPercentiles {
  double p50{0.0};
  double p95{0.0};
  double p99{0.0};
  double max{0.0};
};

struct MotionRunSummary {
  uint64_t runIndex{0};
  uint64_t frames{0};
  double durationMs{0.0};
  double fps{0.0};
  uint64_t dropped120{0};
  uint64_t dropped60{0};

  MotionMetricPercentiles dtMs{};
  MotionMetricPercentiles onFrameUs{};
  MotionMetricPercentiles tickUs{};
  MotionMetricPercentiles commitHookUs{};
  MotionMetricPercentiles commitWalkUs{};
  MotionMetricPercentiles commitEngineUs{};
  MotionMetricPercentiles commitCloneUs{};
  MotionMetricPercentiles measureUs{};
  MotionMetricPercentiles measureRustUs{};
  MotionMetricPercentiles layoutUs{};
  MotionMetricPercentiles layoutRustUs{};
  MotionMetricPercentiles applyFramesUs{};
  MotionMetricPercentiles mountUs{};

  uint64_t propsCloned{0};
  uint64_t commitOsLogs{0};
  uint64_t measureCalls{0};
  uint64_t layoutCalls{0};
  uint64_t foreignLeafMeasures{0};
  uint64_t foreignLeafReLayouts{0};
  uint64_t stateUpdates{0};
  uint64_t paintApplies{0};
  uint64_t layoutMetricUpdates{0};
  uint64_t reconcileHostLayerCalls{0};
  int64_t paintResizedViews{0};
  int64_t paintRedrawnLayers{0};
};

class NucRnMotionStats {
 public:
  static constexpr size_t kMaxSamplesPerRun = 4096;
  static constexpr double kDrop120ThresholdMs = 9.5;
  static constexpr double kDrop60ThresholdMs = 18.0;

  static NucRnMotionStats& instance() noexcept {
    static NucRnMotionStats sInstance;
    return sInstance;
  }

  static double steadyNowUs() noexcept {
    const auto now = std::chrono::steady_clock::now().time_since_epoch();
    return std::chrono::duration<double, std::micro>(now).count();
  }

  bool isEnabled() const noexcept {
    return enabled_.load(std::memory_order_relaxed);
  }

  void setEnabled(bool enabled) noexcept {
    enabled_.store(enabled, std::memory_order_relaxed);
  }

  bool inRun() const noexcept {
    if (!isEnabled()) {
      return false;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    return inRun_;
  }

  bool inFrame() const noexcept {
    if (!isEnabled()) {
      return false;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    return inFrame_;
  }

  void beginRun(int64_t paintResizedSnapshot, int64_t paintRedrawnSnapshot) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (inRun_) {
      return;
    }
    inRun_ = true;
    inFrame_ = false;
    hasFirstTimestamp_ = false;
    firstTimestampMs_ = 0.0;
    lastTimestampMs_ = 0.0;
    startPaintResized_ = paintResizedSnapshot;
    startPaintRedrawn_ = paintRedrawnSnapshot;
    totalFramesInRun_ = 0;
    dropped120_ = 0;
    dropped60_ = 0;
    totals_ = RunCounterTotals{};
    samples_.clear();
    if (samples_.capacity() < 128) {
      samples_.reserve(128);
    }
  }

  void beginFrame(double timestampMs) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inRun_) {
      inRun_ = true;
      hasFirstTimestamp_ = false;
      firstTimestampMs_ = 0.0;
      lastTimestampMs_ = 0.0;
      startPaintResized_ = 0;
      startPaintRedrawn_ = 0;
      totalFramesInRun_ = 0;
      dropped120_ = 0;
      dropped60_ = 0;
      totals_ = RunCounterTotals{};
      samples_.clear();
    }
    current_ = MotionFrameSample{};
    nestedSubLayoutUs_ = 0.0;
    if (!hasFirstTimestamp_) {
      hasFirstTimestamp_ = true;
      firstTimestampMs_ = timestampMs;
      lastTimestampMs_ = timestampMs;
      current_.frameDtMs = 0.0;
    } else {
      const double dt = timestampMs - lastTimestampMs_;
      current_.frameDtMs = (std::isfinite(dt) && dt > 0.0) ? dt : 0.0;
      lastTimestampMs_ = timestampMs;
      if (current_.frameDtMs > kDrop120ThresholdMs) {
        dropped120_++;
      }
      if (current_.frameDtMs > kDrop60ThresholdMs) {
        dropped60_++;
      }
    }
    inFrame_ = true;
  }

  void recordTickUs(double us) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.tickUs += sanitizeNonNeg(us);
  }

  void recordCommitSurfaceUs(double us) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.commitSurfaceUs += sanitizeNonNeg(us);
  }

  void recordCommitHook(
      double totalUs,
      double walkUs,
      double engineUs,
      double cloneUs,
      uint32_t propsCloned,
      bool emittedLog) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.commitHookUs += sanitizeNonNeg(totalUs);
    current_.commitWalkUs += sanitizeNonNeg(walkUs);
    current_.commitEngineUs += sanitizeNonNeg(engineUs);
    current_.commitCloneUs += sanitizeNonNeg(cloneUs);
    current_.propsCloned += propsCloned;
    if (emittedLog) {
      current_.commitOsLogs += 1;
    }
  }

  void recordMeasure(double totalUs, double rustUs, bool nested = false) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.measureUs += sanitizeNonNeg(totalUs);
    current_.measureRustUs += sanitizeNonNeg(rustUs);
    current_.measureCalls += 1;
    if (nested) {
      nestedSubLayoutUs_ += sanitizeNonNeg(totalUs);
    }
  }

  void recordLayout(double totalUs, double rustUs, double applyFramesUs, bool nested = false) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    const double cleanTotal = sanitizeNonNeg(totalUs);
    const double cleanApply = sanitizeNonNeg(applyFramesUs);
    if (!nested) {
      // Subtract nested island measure/layout time invoked via foreign leaves (e.g. ScrollView)
      // so outer island `layoutUs`/`applyFramesUs` do not double-count inner island work.
      const double sub = nestedSubLayoutUs_;
      nestedSubLayoutUs_ = 0.0;
      current_.layoutUs += std::max(0.0, cleanTotal - sub);
      current_.applyFramesUs += std::max(0.0, cleanApply - sub);
    } else {
      current_.layoutUs += cleanTotal;
      current_.applyFramesUs += cleanApply;
      nestedSubLayoutUs_ += cleanTotal;
    }
    current_.layoutRustUs += sanitizeNonNeg(rustUs);
    current_.layoutCalls += 1;
  }

  void recordForeignLeafMeasure() {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.foreignLeafMeasures += 1;
  }

  void recordForeignLeafReLayout() {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.foreignLeafReLayouts += 1;
  }

  void recordStateUpdate(bool appliedPaint) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.stateUpdates += 1;
    if (appliedPaint) {
      current_.paintApplies += 1;
    }
  }

  void recordLayoutMetricUpdate() {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.layoutMetricUpdates += 1;
  }

  void recordReconcileHostLayer() {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.reconcileHostLayerCalls += 1;
  }

  void endFrame(double totalOnFrameUs) {
    if (!isEnabled()) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inFrame_) {
      return;
    }
    current_.totalOnFrameUs = sanitizeNonNeg(totalOnFrameUs);
    const double accountedCommitUs =
        current_.commitHookUs + current_.measureUs + current_.layoutUs;
    current_.mountUs = std::max(0.0, current_.commitSurfaceUs - accountedCommitUs);

    totalFramesInRun_++;
    totals_.propsCloned += current_.propsCloned;
    totals_.commitOsLogs += current_.commitOsLogs;
    totals_.measureCalls += current_.measureCalls;
    totals_.layoutCalls += current_.layoutCalls;
    totals_.foreignLeafMeasures += current_.foreignLeafMeasures;
    totals_.foreignLeafReLayouts += current_.foreignLeafReLayouts;
    totals_.stateUpdates += current_.stateUpdates;
    totals_.paintApplies += current_.paintApplies;
    totals_.layoutMetricUpdates += current_.layoutMetricUpdates;
    totals_.reconcileHostLayerCalls += current_.reconcileHostLayerCalls;

    if (samples_.size() < kMaxSamplesPerRun) {
      samples_.push_back(current_);
    }
    inFrame_ = false;
  }

  bool finishRunSummary(
      int64_t paintResizedSnapshot,
      int64_t paintRedrawnSnapshot,
      MotionRunSummary& outSummary) {
    if (!isEnabled()) {
      return false;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (!inRun_) {
      return false;
    }
    inRun_ = false;
    inFrame_ = false;
    if (totalFramesInRun_ == 0 || samples_.empty()) {
      samples_.clear();
      return false;
    }

    runIndex_++;
    outSummary = MotionRunSummary{};
    outSummary.runIndex = runIndex_;
    outSummary.frames = totalFramesInRun_;
    outSummary.durationMs = std::max(0.0, lastTimestampMs_ - firstTimestampMs_);
    outSummary.fps = (totalFramesInRun_ > 1 && outSummary.durationMs > 0.0)
        ? (static_cast<double>(totalFramesInRun_ - 1) * 1000.0 / outSummary.durationMs)
        : 0.0;
    outSummary.dropped120 = dropped120_;
    outSummary.dropped60 = dropped60_;

    outSummary.propsCloned = totals_.propsCloned;
    outSummary.commitOsLogs = totals_.commitOsLogs;
    outSummary.measureCalls = totals_.measureCalls;
    outSummary.layoutCalls = totals_.layoutCalls;
    outSummary.foreignLeafMeasures = totals_.foreignLeafMeasures;
    outSummary.foreignLeafReLayouts = totals_.foreignLeafReLayouts;
    outSummary.stateUpdates = totals_.stateUpdates;
    outSummary.paintApplies = totals_.paintApplies;
    outSummary.layoutMetricUpdates = totals_.layoutMetricUpdates;
    outSummary.reconcileHostLayerCalls = totals_.reconcileHostLayerCalls;
    outSummary.paintResizedViews = paintResizedSnapshot - startPaintResized_;
    outSummary.paintRedrawnLayers = paintRedrawnSnapshot - startPaintRedrawn_;

    std::vector<double> buf;
    buf.reserve(samples_.size());

    auto computeDt = [&]() {
      buf.clear();
      for (const auto& s : samples_) {
        if (s.frameDtMs > 0.0) {
          buf.push_back(s.frameDtMs);
        }
      }
      return computePercentiles(buf);
    };

    auto computeField = [&](auto getter) {
      buf.clear();
      for (const auto& s : samples_) {
        buf.push_back(getter(s));
      }
      return computePercentiles(buf);
    };

    outSummary.dtMs = computeDt();
    outSummary.onFrameUs = computeField([](const MotionFrameSample& s) { return s.totalOnFrameUs; });
    outSummary.tickUs = computeField([](const MotionFrameSample& s) { return s.tickUs; });
    outSummary.commitHookUs = computeField([](const MotionFrameSample& s) { return s.commitHookUs; });
    outSummary.commitWalkUs = computeField([](const MotionFrameSample& s) { return s.commitWalkUs; });
    outSummary.commitEngineUs = computeField([](const MotionFrameSample& s) { return s.commitEngineUs; });
    outSummary.commitCloneUs = computeField([](const MotionFrameSample& s) { return s.commitCloneUs; });
    outSummary.measureUs = computeField([](const MotionFrameSample& s) { return s.measureUs; });
    outSummary.measureRustUs = computeField([](const MotionFrameSample& s) { return s.measureRustUs; });
    outSummary.layoutUs = computeField([](const MotionFrameSample& s) { return s.layoutUs; });
    outSummary.layoutRustUs = computeField([](const MotionFrameSample& s) { return s.layoutRustUs; });
    outSummary.applyFramesUs = computeField([](const MotionFrameSample& s) { return s.applyFramesUs; });
    outSummary.mountUs = computeField([](const MotionFrameSample& s) { return s.mountUs; });

    samples_.clear();
    return true;
  }

  static std::string formatSummary(const MotionRunSummary& s) {
    char buf[768];
    std::snprintf(
        buf,
        sizeof(buf),
        "[nucss-rn-stats] run=#%llu frames=%llu dur=%.1fms fps=%.1f drop120=%llu drop60=%llu"
        " | dt_ms p50=%.2f p95=%.2f p99=%.2f max=%.2f"
        " | onFrame_us p50=%.0f p95=%.0f p99=%.0f max=%.0f"
        " | tick=%.0f/%.0f commitHook=%.0f/%.0f(w=%.0f e=%.0f c=%.0f)"
        " measure=%.0f/%.0f(r=%.0f) layout=%.0f/%.0f(r=%.0f a=%.0f) mount=%.0f/%.0f"
        " | cloned=%llu oslog=%llu mN=%llu lN=%llu leafM=%llu leafL=%llu"
        " stateUpd=%llu paintApp=%llu metricsUpd=%llu reconcile=%llu resized=%lld redrawn=%lld",
        static_cast<unsigned long long>(s.runIndex),
        static_cast<unsigned long long>(s.frames),
        s.durationMs,
        s.fps,
        static_cast<unsigned long long>(s.dropped120),
        static_cast<unsigned long long>(s.dropped60),
        s.dtMs.p50,
        s.dtMs.p95,
        s.dtMs.p99,
        s.dtMs.max,
        s.onFrameUs.p50,
        s.onFrameUs.p95,
        s.onFrameUs.p99,
        s.onFrameUs.max,
        s.tickUs.p50,
        s.tickUs.p99,
        s.commitHookUs.p50,
        s.commitHookUs.p99,
        s.commitWalkUs.p50,
        s.commitEngineUs.p50,
        s.commitCloneUs.p50,
        s.measureUs.p50,
        s.measureUs.p99,
        s.measureRustUs.p50,
        s.layoutUs.p50,
        s.layoutUs.p99,
        s.layoutRustUs.p50,
        s.applyFramesUs.p50,
        s.mountUs.p50,
        s.mountUs.p99,
        static_cast<unsigned long long>(s.propsCloned),
        static_cast<unsigned long long>(s.commitOsLogs),
        static_cast<unsigned long long>(s.measureCalls),
        static_cast<unsigned long long>(s.layoutCalls),
        static_cast<unsigned long long>(s.foreignLeafMeasures),
        static_cast<unsigned long long>(s.foreignLeafReLayouts),
        static_cast<unsigned long long>(s.stateUpdates),
        static_cast<unsigned long long>(s.paintApplies),
        static_cast<unsigned long long>(s.layoutMetricUpdates),
        static_cast<unsigned long long>(s.reconcileHostLayerCalls),
        static_cast<long long>(s.paintResizedViews),
        static_cast<long long>(s.paintRedrawnLayers));
    return std::string(buf);
  }

  std::string finishRun(int64_t paintResizedSnapshot, int64_t paintRedrawnSnapshot) {
    MotionRunSummary summary{};
    if (!finishRunSummary(paintResizedSnapshot, paintRedrawnSnapshot, summary)) {
      return {};
    }
    return formatSummary(summary);
  }

  void resetForTest() {
    std::lock_guard<std::mutex> lock(mutex_);
    inRun_ = false;
    inFrame_ = false;
    hasFirstTimestamp_ = false;
    firstTimestampMs_ = 0.0;
    lastTimestampMs_ = 0.0;
    startPaintResized_ = 0;
    startPaintRedrawn_ = 0;
    runIndex_ = 0;
    totalFramesInRun_ = 0;
    dropped120_ = 0;
    dropped60_ = 0;
    totals_ = RunCounterTotals{};
    current_ = MotionFrameSample{};
    nestedSubLayoutUs_ = 0.0;
    samples_.clear();
  }

 private:
  struct RunCounterTotals {
    uint64_t propsCloned{0};
    uint64_t commitOsLogs{0};
    uint64_t measureCalls{0};
    uint64_t layoutCalls{0};
    uint64_t foreignLeafMeasures{0};
    uint64_t foreignLeafReLayouts{0};
    uint64_t stateUpdates{0};
    uint64_t paintApplies{0};
    uint64_t layoutMetricUpdates{0};
    uint64_t reconcileHostLayerCalls{0};
  };

  static double sanitizeNonNeg(double v) noexcept {
    return (std::isfinite(v) && v > 0.0) ? v : 0.0;
  }

  static MotionMetricPercentiles computePercentiles(std::vector<double>& values) {
    MotionMetricPercentiles out{};
    if (values.empty()) {
      return out;
    }
    std::sort(values.begin(), values.end());
    const size_t n = values.size();
    auto atPct = [&](double p) -> double {
      const double raw = std::ceil(p * static_cast<double>(n));
      const size_t idx =
          raw <= 1.0 ? 0u : std::min(n - 1u, static_cast<size_t>(raw) - 1u);
      return values[idx];
    };
    out.p50 = atPct(0.50);
    out.p95 = atPct(0.95);
    out.p99 = atPct(0.99);
    out.max = values.back();
    return out;
  }

  std::atomic<bool> enabled_{false};
  mutable std::mutex mutex_;
  bool inRun_{false};
  bool inFrame_{false};
  bool hasFirstTimestamp_{false};
  double firstTimestampMs_{0.0};
  double lastTimestampMs_{0.0};
  int64_t startPaintResized_{0};
  int64_t startPaintRedrawn_{0};
  uint64_t runIndex_{0};
  uint64_t totalFramesInRun_{0};
  uint64_t dropped120_{0};
  uint64_t dropped60_{0};
  RunCounterTotals totals_{};
  MotionFrameSample current_{};
  double nestedSubLayoutUs_{0.0};
  std::vector<MotionFrameSample> samples_;
};

} // namespace nucss::rnlite
