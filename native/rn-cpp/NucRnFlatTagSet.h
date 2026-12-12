#pragma once

#include <cstddef>
#include <cstdint>
#include <iterator>
#include <utility>
#include <vector>

namespace nucss::rnlite {

// Set of view tags in one open-addressed table: no allocation per element, and `clear()` keeps the
// table for reuse. Occupancy is a separate bitmap, so every tag value (including 0 and negatives)
// can be stored. There is no `erase`: the sets it serves only grow during a commit. Iteration order
// is unspecified, as with `std::unordered_set`.
class FlatTagSet {
 public:
  using value_type = int32_t;

  class const_iterator {
   public:
    using iterator_category = std::forward_iterator_tag;
    using value_type = int32_t;
    using difference_type = std::ptrdiff_t;
    using pointer = const int32_t*;
    using reference = const int32_t&;

    const_iterator() = default;
    const_iterator(const FlatTagSet* set, size_t slot) noexcept : set_(set), slot_(slot) { skipEmpty(); }

    reference operator*() const noexcept { return set_->keys_[slot_]; }
    pointer operator->() const noexcept { return &set_->keys_[slot_]; }
    const_iterator& operator++() noexcept {
      ++slot_;
      skipEmpty();
      return *this;
    }
    const_iterator operator++(int) noexcept {
      const_iterator prev = *this;
      ++*this;
      return prev;
    }
    bool operator==(const const_iterator& o) const noexcept { return slot_ == o.slot_; }
    bool operator!=(const const_iterator& o) const noexcept { return slot_ != o.slot_; }

   private:
    void skipEmpty() noexcept {
      const size_t cap = set_ != nullptr ? set_->keys_.size() : 0;
      while (slot_ < cap) {
        const uint64_t word = set_->used_[slot_ >> 6] >> (slot_ & 63);
        if (word != 0) {
          slot_ += static_cast<size_t>(__builtin_ctzll(word));
          return;
        }
        slot_ = (slot_ | 63) + 1;
      }
      slot_ = cap;
    }

    const FlatTagSet* set_{nullptr};
    size_t slot_{0};
  };
  using iterator = const_iterator;

  struct InsertResult {
    bool second{false};
  };

  FlatTagSet() = default;
  FlatTagSet(const FlatTagSet&) = default;
  FlatTagSet& operator=(const FlatTagSet&) = default;
  // A moved-from set is empty (not just storage-less with a stale size).
  FlatTagSet(FlatTagSet&& other) noexcept
      : keys_(std::move(other.keys_)),
        used_(std::move(other.used_)),
        size_(std::exchange(other.size_, 0)) {
    other.keys_.clear();
    other.used_.clear();
  }
  FlatTagSet& operator=(FlatTagSet&& other) noexcept {
    if (this != &other) {
      keys_ = std::move(other.keys_);
      used_ = std::move(other.used_);
      size_ = std::exchange(other.size_, 0);
      other.keys_.clear();
      other.used_.clear();
    }
    return *this;
  }

  InsertResult insert(int32_t tag) {
    if ((size_ + 1) * 4 > keys_.size() * 3) {
      rehash(keys_.empty() ? kMinCapacity : keys_.size() * 2);
    }
    const size_t mask = keys_.size() - 1;
    for (size_t slot = hashSlot(tag, mask);; slot = (slot + 1) & mask) {
      if (!isUsed(slot)) {
        keys_[slot] = tag;
        used_[slot >> 6] |= (uint64_t{1} << (slot & 63));
        ++size_;
        return InsertResult{true};
      }
      if (keys_[slot] == tag) {
        return InsertResult{false};
      }
    }
  }

  bool contains(int32_t tag) const noexcept {
    if (size_ == 0) {
      return false;
    }
    const size_t mask = keys_.size() - 1;
    for (size_t slot = hashSlot(tag, mask);; slot = (slot + 1) & mask) {
      if (!isUsed(slot)) {
        return false;
      }
      if (keys_[slot] == tag) {
        return true;
      }
    }
  }

  void reserve(size_t count) {
    size_t cap = keys_.empty() ? kMinCapacity : keys_.size();
    while (count * 4 > cap * 3) {
      cap *= 2;
    }
    if (cap > keys_.size()) {
      rehash(cap);
    }
  }

  void clear() noexcept {
    for (auto& word : used_) {
      word = 0;
    }
    size_ = 0;
  }

  size_t size() const noexcept { return size_; }
  bool empty() const noexcept { return size_ == 0; }
  size_t capacity() const noexcept { return keys_.size(); }

  const_iterator begin() const noexcept { return const_iterator(this, 0); }
  const_iterator end() const noexcept { return const_iterator(this, keys_.size()); }

 private:
  static constexpr size_t kMinCapacity = 16;

  static size_t hashSlot(int32_t tag, size_t mask) noexcept {
    // Fibonacci hashing spreads the sequential tags Fabric allocates across the table.
    const uint64_t h = static_cast<uint64_t>(static_cast<uint32_t>(tag)) * 0x9e3779b97f4a7c15ULL;
    return static_cast<size_t>(h >> 32) & mask;
  }

  bool isUsed(size_t slot) const noexcept { return ((used_[slot >> 6] >> (slot & 63)) & 1u) != 0; }

  void rehash(size_t capacity) {
    std::vector<int32_t> oldKeys = std::move(keys_);
    std::vector<uint64_t> oldUsed = std::move(used_);
    keys_.assign(capacity, 0);
    used_.assign((capacity + 63) / 64, 0);
    size_ = 0;
    const size_t mask = capacity - 1;
    for (size_t slot = 0; slot < oldKeys.size(); ++slot) {
      if (((oldUsed[slot >> 6] >> (slot & 63)) & 1u) == 0) {
        continue;
      }
      size_t s = hashSlot(oldKeys[slot], mask);
      while (isUsed(s)) {
        s = (s + 1) & mask;
      }
      keys_[s] = oldKeys[slot];
      used_[s >> 6] |= (uint64_t{1} << (s & 63));
      ++size_;
    }
  }

  std::vector<int32_t> keys_;
  std::vector<uint64_t> used_;
  size_t size_{0};
};

} // namespace nucss::rnlite
