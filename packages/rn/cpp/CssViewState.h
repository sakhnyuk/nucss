#pragma once

#include <cmath>
#include <cstdint>
#include <cstring>
#include <memory>
#include <mutex>
#include <unordered_map>
#include <vector>

#ifdef RN_SERIALIZABLE_STATE
#include <folly/dynamic.h>
#endif

#ifndef NUC_RN_UNIT_TEST_NO_FABRIC
#include <react/renderer/core/ShadowNode.h>
#include <react/renderer/core/ShadowNodeFamily.h>
#endif

#include "nucss_rn.h"

namespace facebook::react {

struct CssViewMeasureCacheKey {
  const void* familyPtr{nullptr};
  const void* propsPtr{nullptr};
  uint64_t stateRevision{0};
  uint64_t contentFingerprint{0};
  uint32_t knownWBits{0};
  uint32_t knownHBits{0};
  uint32_t availWBits{0};
  uint32_t availHBits{0};
  uint32_t scaleBits{0};
  uint32_t fontScaleBits{0};
  uint8_t availWMode{0};
  uint8_t availHMode{0};
  uint8_t layoutDirection{0};

  static uint32_t canonicalFloatBits(float v) noexcept {
    if (std::isnan(v)) {
      return 0x7fc00000u;
    }
    if (v == 0.0f) {
      return 0u; // normalize -0.0f and +0.0f
    }
    uint32_t bits = 0;
    std::memcpy(&bits, &v, sizeof(bits));
    return bits;
  }

  static CssViewMeasureCacheKey make(
      const void* familyPtr,
      const void* propsPtr,
      uint64_t stateRevision,
      uint64_t contentFingerprint,
      float knownW,
      float knownH,
      float availW,
      float availH,
      uint8_t availWMode,
      uint8_t availHMode,
      float pointScaleFactor,
      float fontSizeMultiplier,
      uint8_t layoutDirection) noexcept {
    CssViewMeasureCacheKey k{};
    k.familyPtr = familyPtr;
    k.propsPtr = propsPtr;
    k.stateRevision = stateRevision;
    k.contentFingerprint = contentFingerprint;
    k.knownWBits = canonicalFloatBits(knownW);
    k.knownHBits = canonicalFloatBits(knownH);
    k.availWBits = canonicalFloatBits(availW);
    k.availHBits = canonicalFloatBits(availH);
    k.scaleBits = canonicalFloatBits(pointScaleFactor);
    k.fontScaleBits = canonicalFloatBits(fontSizeMultiplier);
    k.availWMode = availWMode;
    k.availHMode = availHMode;
    k.layoutDirection = layoutDirection;
    return k;
  }

  bool operator==(const CssViewMeasureCacheKey& o) const noexcept = default;
};

struct CssViewMeasureCacheKeyHash {
  size_t operator()(const CssViewMeasureCacheKey& k) const noexcept {
    uint64_t h = reinterpret_cast<uintptr_t>(k.familyPtr);
    auto mix = [&](uint64_t v) {
      h ^= v + 0x9e3779b97f4a7c15ULL + (h << 6) + (h >> 2);
    };
    mix(reinterpret_cast<uintptr_t>(k.propsPtr));
    mix(k.stateRevision);
    mix(k.contentFingerprint);
    mix((static_cast<uint64_t>(k.knownWBits) << 32) | k.knownHBits);
    mix((static_cast<uint64_t>(k.availWBits) << 32) | k.availHBits);
    mix((static_cast<uint64_t>(k.scaleBits) << 32) | k.fontScaleBits);
    mix(static_cast<uint64_t>(k.availWMode) |
        (static_cast<uint64_t>(k.availHMode) << 8) |
        (static_cast<uint64_t>(k.layoutDirection) << 16));
    return static_cast<size_t>(h);
  }
};

// Persistent cross-commit measurement cache for direct foreign leaves inside a Taffy island.
// Keyed by `(ShadowNodeFamily*, Props*, stateRevision, contentFingerprint)` + constraints + scale +
// fontScale + direction so cached measurements survive `layout()` ShadowNode clones across commits!
// Uses `std::weak_ptr<const void>` validation on both `family` and `props` to eliminate allocator
// ABA collisions. `mutex_` is a strict leaf mutex (never held across `measure()` or
// `NucRnRegistry::mutex()`).
class CssViewMeasureCache final {
 public:
  static constexpr size_t kMaxEntries = 4096;

  bool lookup(
      const CssViewMeasureCacheKey& key,
      const void* expectedFamily,
      const void* expectedProps,
      NucRnSize& outSize) const {
    std::lock_guard<std::mutex> lock(mutex_);
    auto it = map_.find(key);
    if (it == map_.end()) {
      return false;
    }
    auto famLocked = it->second.familyWeak.lock();
    auto propsLocked = it->second.propsWeak.lock();
    if (!famLocked || famLocked.get() != expectedFamily ||
        !propsLocked || propsLocked.get() != expectedProps) {
      map_.erase(it);
      return false;
    }
    outSize = it->second.size;
    return true;
  }

  void store(
      const CssViewMeasureCacheKey& key,
      const std::shared_ptr<const void>& familyShared,
      const std::shared_ptr<const void>& propsShared,
      NucRnSize size) {
    if (!familyShared || !propsShared) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (map_.size() >= kMaxEntries) {
      for (auto it = map_.begin(); it != map_.end();) {
        if (it->second.familyWeak.expired() || it->second.propsWeak.expired()) {
          it = map_.erase(it);
        } else {
          ++it;
        }
      }
      if (map_.size() >= kMaxEntries) {
        map_.clear();
      }
    }
    map_.insert_or_assign(
        key,
        Entry{
            .familyWeak = familyShared,
            .propsWeak = propsShared,
            .size = size,
        });
  }

  void clear() {
    std::lock_guard<std::mutex> lock(mutex_);
    map_.clear();
  }

  size_t size() const {
    std::lock_guard<std::mutex> lock(mutex_);
    return map_.size();
  }

 private:
  struct Entry {
    std::weak_ptr<const void> familyWeak;
    std::weak_ptr<const void> propsWeak;
    NucRnSize size{0.0f, 0.0f};
  };

  mutable std::mutex mutex_;
  mutable std::unordered_map<CssViewMeasureCacheKey, Entry, CssViewMeasureCacheKeyHash> map_;
};

using SharedByteBuffer = std::shared_ptr<const std::vector<uint8_t>>;

class CssViewState final {
 public:
  uint64_t paintRev{0};
  SharedByteBuffer paintBytes;
  uint64_t motionRev{0};
  SharedByteBuffer motionBytes;
  bool initialized{false};
  bool needsView{false};
  bool isIslandRoot{true};
  bool yogaPassthrough{false};
  bool nativePaint{false};
  bool hasZIndex{false};
  bool hidden{false};
  bool isContents{false};
  int32_t zIndex{0};
  uint64_t layoutVersion{0};
  std::shared_ptr<CssViewMeasureCache> measureCache;

  CssViewState() = default;

  // Implicit state for `<CssView>` nodes whose `ShadowNode::state_` is `nullptr` (the default for
  // newly created `YogaPassthrough + NativePaint` views until `CssPaint`, `CssMotion`, Taffy,
  // `display: contents`, or explicit `z-index` requires materializing a `ConcreteState`).
  static const CssViewState& defaultPassthrough() noexcept {
    static const CssViewState kDefault = [] {
      CssViewState s{};
      s.initialized = false;
      s.needsView = false;
      s.isIslandRoot = false;
      s.yogaPassthrough = true;
      s.nativePaint = true;
      s.hasZIndex = false;
      s.hidden = false;
      s.isContents = false;
      s.zIndex = 0;
      s.layoutVersion = 0;
      return s;
    }();
    return kDefault;
  }

#ifdef RN_SERIALIZABLE_STATE
  CssViewState(const CssViewState& previousState, folly::dynamic data)
      : paintRev(previousState.paintRev),
        paintBytes(previousState.paintBytes),
        motionRev(previousState.motionRev),
        motionBytes(previousState.motionBytes),
        initialized(previousState.initialized),
        needsView(previousState.needsView),
        isIslandRoot(previousState.isIslandRoot),
        yogaPassthrough(previousState.yogaPassthrough),
        nativePaint(previousState.nativePaint),
        hasZIndex(previousState.hasZIndex),
        hidden(previousState.hidden),
        isContents(previousState.isContents),
        zIndex(previousState.zIndex),
        layoutVersion(previousState.layoutVersion),
        measureCache(previousState.measureCache) {
    if (data.isObject()) {
      if (auto it = data.find("paintRev"); it != data.items().end() && it->second.isInt()) {
        paintRev = static_cast<uint64_t>(it->second.asInt());
      }
      if (auto it = data.find("motionRev"); it != data.items().end() && it->second.isInt()) {
        motionRev = static_cast<uint64_t>(it->second.asInt());
      }
      if (auto it = data.find("needsView"); it != data.items().end() && it->second.isBool()) {
        needsView = it->second.asBool();
      }
    }
  }

  folly::dynamic getDynamic() const {
    return folly::dynamic::object(
        "paintRev", static_cast<int64_t>(paintRev))(
        "motionRev", static_cast<int64_t>(motionRev))(
        "needsView", needsView)(
        "zIndex", static_cast<int64_t>(zIndex));
  }
#endif
};

} // namespace facebook::react
