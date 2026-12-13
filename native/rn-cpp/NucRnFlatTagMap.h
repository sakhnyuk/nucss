#pragma once

#include <cstddef>
#include <cstdint>
#include <limits>
#include <utility>
#include <vector>

namespace nucss::rnlite {

// Tag-keyed map backed by a contiguous entry vector and an open-addressed index table.
// Avoids per-node heap allocations during commit patch collection while preserving O(1) lookup,
// dense iteration (`for (const auto& [tag, val] : map)`), and arbitrary `int32_t` keys (including
// 0 and negative values). Does not support `erase`: commit-scoped maps only grow during a commit.
template <typename V>
class FlatTagMap {
 public:
  using key_type = int32_t;
  using mapped_type = V;
  using value_type = std::pair<int32_t, V>;
  using iterator = typename std::vector<value_type>::iterator;
  using const_iterator = typename std::vector<value_type>::const_iterator;

  FlatTagMap() = default;
  FlatTagMap(const FlatTagMap&) = default;
  FlatTagMap& operator=(const FlatTagMap&) = default;

  FlatTagMap(FlatTagMap&& other) noexcept
      : entries_(std::move(other.entries_)), slots_(std::move(other.slots_)) {
    other.entries_.clear();
    other.slots_.clear();
  }

  FlatTagMap& operator=(FlatTagMap&& other) noexcept {
    if (this != &other) {
      entries_ = std::move(other.entries_);
      slots_ = std::move(other.slots_);
      other.entries_.clear();
      other.slots_.clear();
    }
    return *this;
  }

  template <typename U>
  std::pair<iterator, bool> insert_or_assign(int32_t tag, U&& value) {
    if ((entries_.size() + 1) * 4 > slots_.size() * 3) {
      rehash(slots_.empty() ? kMinCapacity : slots_.size() * 2);
    }
    const size_t mask = slots_.size() - 1;
    for (size_t slot = hashSlot(tag, mask);; slot = (slot + 1) & mask) {
      const uint32_t encoded = slots_[slot];
      if (encoded == 0) {
        const size_t idx = entries_.size();
        entries_.emplace_back(tag, std::forward<U>(value));
        slots_[slot] = static_cast<uint32_t>(idx + 1);
        return {entries_.begin() + static_cast<std::ptrdiff_t>(idx), true};
      }
      const size_t idx = static_cast<size_t>(encoded - 1);
      if (entries_[idx].first == tag) {
        entries_[idx].second = std::forward<U>(value);
        return {entries_.begin() + static_cast<std::ptrdiff_t>(idx), false};
      }
    }
  }

  template <typename... Args>
  std::pair<iterator, bool> try_emplace(int32_t tag, Args&&... args) {
    if ((entries_.size() + 1) * 4 > slots_.size() * 3) {
      rehash(slots_.empty() ? kMinCapacity : slots_.size() * 2);
    }
    const size_t mask = slots_.size() - 1;
    for (size_t slot = hashSlot(tag, mask);; slot = (slot + 1) & mask) {
      const uint32_t encoded = slots_[slot];
      if (encoded == 0) {
        const size_t idx = entries_.size();
        entries_.emplace_back(
            std::piecewise_construct,
            std::forward_as_tuple(tag),
            std::forward_as_tuple(std::forward<Args>(args)...));
        slots_[slot] = static_cast<uint32_t>(idx + 1);
        return {entries_.begin() + static_cast<std::ptrdiff_t>(idx), true};
      }
      const size_t idx = static_cast<size_t>(encoded - 1);
      if (entries_[idx].first == tag) {
        return {entries_.begin() + static_cast<std::ptrdiff_t>(idx), false};
      }
    }
  }

  iterator find(int32_t tag) noexcept {
    const size_t idx = findIndex(tag);
    if (idx == kNotFound) {
      return entries_.end();
    }
    return entries_.begin() + static_cast<std::ptrdiff_t>(idx);
  }

  const_iterator find(int32_t tag) const noexcept {
    const size_t idx = findIndex(tag);
    if (idx == kNotFound) {
      return entries_.end();
    }
    return entries_.begin() + static_cast<std::ptrdiff_t>(idx);
  }

  bool contains(int32_t tag) const noexcept { return findIndex(tag) != kNotFound; }

  void reserve(size_t count) {
    if (count > entries_.capacity()) {
      entries_.reserve(count);
    }
    size_t cap = slots_.empty() ? kMinCapacity : slots_.size();
    while (count * 4 > cap * 3) {
      cap *= 2;
    }
    if (cap > slots_.size()) {
      rehash(cap);
    }
  }

  void clear() noexcept {
    entries_.clear();
    for (auto& s : slots_) {
      s = 0;
    }
  }

  size_t size() const noexcept { return entries_.size(); }
  bool empty() const noexcept { return entries_.empty(); }
  size_t bucket_capacity() const noexcept { return slots_.size(); }

  iterator begin() noexcept { return entries_.begin(); }
  iterator end() noexcept { return entries_.end(); }
  const_iterator begin() const noexcept { return entries_.begin(); }
  const_iterator end() const noexcept { return entries_.end(); }
  const_iterator cbegin() const noexcept { return entries_.cbegin(); }
  const_iterator cend() const noexcept { return entries_.cend(); }

 private:
  static constexpr size_t kMinCapacity = 16;
  static constexpr size_t kNotFound = std::numeric_limits<size_t>::max();

  static size_t hashSlot(int32_t tag, size_t mask) noexcept {
    const uint64_t h = static_cast<uint64_t>(static_cast<uint32_t>(tag)) * 0x9e3779b97f4a7c15ULL;
    return static_cast<size_t>(h >> 32) & mask;
  }

  size_t findIndex(int32_t tag) const noexcept {
    if (entries_.empty() || slots_.empty()) {
      return kNotFound;
    }
    const size_t mask = slots_.size() - 1;
    for (size_t slot = hashSlot(tag, mask);; slot = (slot + 1) & mask) {
      const uint32_t encoded = slots_[slot];
      if (encoded == 0) {
        return kNotFound;
      }
      const size_t idx = static_cast<size_t>(encoded - 1);
      if (entries_[idx].first == tag) {
        return idx;
      }
    }
  }

  void rehash(size_t capacity) {
    slots_.assign(capacity, 0);
    const size_t mask = capacity - 1;
    for (size_t idx = 0; idx < entries_.size(); ++idx) {
      size_t slot = hashSlot(entries_[idx].first, mask);
      while (slots_[slot] != 0) {
        slot = (slot + 1) & mask;
      }
      slots_[slot] = static_cast<uint32_t>(idx + 1);
    }
  }

  std::vector<value_type> entries_;
  std::vector<uint32_t> slots_;
};

} // namespace nucss::rnlite
