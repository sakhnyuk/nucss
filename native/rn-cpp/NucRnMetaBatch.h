#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace nucss::rnlite {

// Dense class-name table with a small per-class inline-flags cache mapping
// `(classId, inlineFlags) -> MetaT` in O(1) without hashing or copying class strings.
//
// `classId == 0` represents an empty/absent class name; `classId >= 1` indexes `entries_[classId - 1]`.
// JS sends `expectedBaseClassId` alongside newly interned class names; a mismatch indicates native
// session reset and rejects the batch without mutating state so JS can re-sync and retry cleanly.
//
// Free of Fabric/JSI headers so all table and self-healing invariants are unit-tested standalone.
template <typename MetaT>
class ClassMetaTable {
 public:
  static constexpr size_t kMaxClasses = 8192;
  static constexpr size_t kInlineFlagCacheSlots = 4;

  struct FlagCacheSlot {
    uint32_t inlineFlags{0};
    MetaT meta{};
  };

  struct ClassEntry {
    std::string className;
    std::array<FlagCacheSlot, kInlineFlagCacheSlots> cache{};
    uint8_t cacheLen{0};
  };

  size_t size() const noexcept { return entries_.size(); }
  bool empty() const noexcept { return entries_.empty(); }

  bool canAppend(size_t expectedBaseClassId, size_t newCount) const noexcept {
    if (expectedBaseClassId != entries_.size()) {
      return false;
    }
    return newCount <= (kMaxClasses - entries_.size());
  }

  bool appendClasses(size_t expectedBaseClassId, const std::vector<std::string>& newClasses) {
    if (!canAppend(expectedBaseClassId, newClasses.size())) {
      return false;
    }
    if (newClasses.empty()) {
      return true;
    }
    entries_.reserve(entries_.size() + newClasses.size());
    for (const std::string& cls : newClasses) {
      ClassEntry entry{};
      entry.className = cls;
      entries_.push_back(std::move(entry));
    }
    return true;
  }

  bool replaceClasses(const std::vector<std::string>& newClasses) {
    if (newClasses.size() > kMaxClasses) {
      return false;
    }
    clear();
    if (newClasses.empty()) {
      return true;
    }
    entries_.reserve(newClasses.size());
    for (const std::string& cls : newClasses) {
      ClassEntry entry{};
      entry.className = cls;
      entries_.push_back(std::move(entry));
    }
    return true;
  }

  std::string_view className(uint32_t classId) const noexcept {
    if (classId == 0 || classId > entries_.size()) {
      return std::string_view{};
    }
    return entries_[classId - 1].className;
  }

  template <typename ResolveFn>
  MetaT resolveOrInsert(uint32_t classId, uint32_t inlineFlags, ResolveFn&& fallbackResolve) {
    if (classId == 0) {
      for (uint8_t i = 0; i < emptyCacheLen_; ++i) {
        if (emptyCache_[i].inlineFlags == inlineFlags) {
          return emptyCache_[i].meta;
        }
      }
      MetaT resolved = fallbackResolve(std::string_view{}, inlineFlags);
      if (emptyCacheLen_ < kInlineFlagCacheSlots) {
        emptyCache_[emptyCacheLen_++] = FlagCacheSlot{
            .inlineFlags = inlineFlags,
            .meta = resolved,
        };
      }
      return resolved;
    }

    if (classId > entries_.size()) {
      return fallbackResolve(std::string_view{}, inlineFlags);
    }

    ClassEntry& entry = entries_[classId - 1];
    for (uint8_t i = 0; i < entry.cacheLen; ++i) {
      if (entry.cache[i].inlineFlags == inlineFlags) {
        return entry.cache[i].meta;
      }
    }
    MetaT resolved = fallbackResolve(std::string_view(entry.className), inlineFlags);
    if (entry.cacheLen < kInlineFlagCacheSlots) {
      entry.cache[entry.cacheLen++] = FlagCacheSlot{
          .inlineFlags = inlineFlags,
          .meta = resolved,
      };
    }
    return resolved;
  }

  void clear() noexcept {
    entries_.clear();
    for (uint8_t i = 0; i < emptyCacheLen_; ++i) {
      emptyCache_[i] = FlagCacheSlot{};
    }
    emptyCacheLen_ = 0;
  }

 private:
  std::vector<ClassEntry> entries_;
  std::array<FlagCacheSlot, kInlineFlagCacheSlots> emptyCache_{};
  uint8_t emptyCacheLen_{0};
};

} // namespace nucss::rnlite
