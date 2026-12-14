#pragma once

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <limits>
#include <map>
#include <memory>
#include <set>
#include <span>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

namespace nucss::rnlite {

// Do not enter ShadowTreeRegistry here. Synchronous commits can dispatch
// didMountItems while visit/enumerate still holds its shared mutex.
template <typename Targets>
auto snapshotPulledRoots(const Targets& targets) {
  using Root = decltype(targets.begin()->second.mountingCoordinator.lock()->getBaseRevision().rootShadowNode);
  std::unordered_map<typename Targets::key_type, Root> roots;
  roots.reserve(targets.size());
  for (const auto& [id, target] : targets) {
    if (auto mountingCoordinator = target.mountingCoordinator.lock()) {
      if (auto root = mountingCoordinator->getBaseRevision().rootShadowNode) {
        roots.emplace(id, std::move(root));
      }
    }
  }
  return roots;
}

// Comparing control blocks never promotes a losing root. Its last release may
// destroy an unmounted family and call back into Fabric while we hold a lock.
template <typename Weak, typename Root>
bool samePreallocOwner(const Weak& candidate, const Root& root) {
  return root && !candidate.expired() &&
      !candidate.owner_before(root) && !root.owner_before(candidate);
}

inline bool needsPreallocDelta(bool disabled, bool accumulated) {
  return !disabled && !accumulated;
}

// A first style on an existing node needs compensation only when Fabric has
// not yet pulled this family. A different family can reuse its numeric tag.
template <typename Root, typename Family>
bool needsFirstPreallocDelta(const Root& base, const Family& family) {
  return base && family.getAncestors(*base).empty();
}

// Keep recursion outside the generic lambda that crashes Clang 18 during capture.
template <typename Node, typename Family>
void erasePulledFamilies(const Node& parent, std::unordered_map<const Family*, bool>& paths) {
  for (const auto& child : parent.getChildren()) {
    auto it = paths.find(&child->getFamily());
    if (it == paths.end()) continue;
    const bool descend = it->second;
    paths.erase(it);
    if (descend) erasePulledFamilies(*child, paths);
  }
}

// getAncestors starts each search at the first sibling. For multiple first
// styles, follow only the branches collected during cloning and scan each
// sibling list once. A family has one immutable parent, even across revisions.
template <typename Root, typename Family, typename Candidates>
void filterFirstPreallocStyles(
    const Root& base, const std::vector<const Family*>& branches, Candidates& candidates) {
  if (!base) {
    candidates.clear();
    return;
  }
  if (candidates.size() == 1) {
    if (!needsFirstPreallocDelta(base, *candidates.front().family)) candidates.clear();
    return;
  }
  std::unordered_map<const Family*, bool> paths;
  paths.reserve(branches.size() + candidates.size());
  for (auto* family : branches) paths.emplace(family, true);
  for (auto& item : candidates) paths.emplace(item.family, false);
  erasePulledFamilies(*base, paths);
  std::erase_if(candidates, [&paths](const auto& item) { return !paths.contains(item.family); });
}

template <typename SurfaceId, typename Tag, typename Payload>
struct PreallocPatch {
  SurfaceId surfaceId{};
  Tag tag{};
  uint64_t commitIndex{0};
  Payload props;
  uint64_t generation{0};
  uint64_t firstSeenCommit{0};
  uint64_t replaces{0};
  uint64_t issued{0};
  bool unresolved{false};
  uint64_t since{0};
  uint64_t until{0};
  std::shared_ptr<const std::unordered_set<std::string>> restoredKeys{};
  uint64_t lifetimeSince{0};
  std::weak_ptr<const void> emitter{};
  uint64_t ticket{0};
};

// Android supplies sparse rawProps. A missing key means "unchanged" only
// after its CSS was already replaced by a baseline value or an explicit reset.
// Keep that provenance per key. New CSS owns its keys again without a copy.
template <typename Patch, typename Object, typename ForEachKey>
void restorePreallocKeys(
    const Patch& previous, Patch& next, const Object* updated, const Object* incoming,
    const Object* baseline, Object merged, ForEachKey forEachKey) {
  std::shared_ptr<std::unordered_set<std::string>> restored;
  forEachKey([&](const std::string& key) {
    if (next.props && next.props->count(key)) return;
    if (!restored) {
      restored = std::make_shared<std::unordered_set<std::string>>();
      if (next.props) merged = *next.props;
    }
    restored->insert(key);
    if (updated && updated->count(key)) {
      merged[key] = updated->at(key);
    } else if (incoming && incoming->count(key)) {
      merged[key] = incoming->at(key);
    } else if (previous.restoredKeys && previous.restoredKeys->contains(key)) {
      merged[key] = previous.props->at(key);
    } else if (baseline && baseline->count(key)) {
      merged[key] = baseline->at(key);
    } else {
      merged[key] = nullptr;
    }
  });
  if (restored) {
    next.props = std::make_shared<const Object>(std::move(merged));
    next.restoredKeys = std::move(restored);
  }
}

// A parent may have a new children list but still use the exact same props.
template <typename Queue, typename Tag, typename Weak, typename Props>
const typename Queue::mapped_type* preallocReplacement(
    const Queue& waiting, Tag tag, uint64_t birth, const Weak& previous, const Props& next) {
  if (waiting.empty()) return nullptr;
  auto it = waiting.find(tag);
  if (it == waiting.end() || it->second.until || it->second.firstSeenCommit != birth ||
      samePreallocOwner(previous, next)) {
    return nullptr;
  }
  return &it->second;
}

// A revision aliases a state of the queue, not a copy of every pending tag.
// Only replacements and removals close an interval. The active payload lives
// in waitingPrealloc, and only tags with a past interval need extra storage.
template <typename Root, typename Patch>
struct PreallocHistory {
  using Tag = decltype(Patch::tag);
  // A pulled Delete is not a UI acknowledgement. Keep the owner, but not
  // its payload or revision, even when the last waiting item was consumed.
  struct Receipt {
    uint64_t birth;
    uint64_t issued;
    uint64_t ticket;
    std::weak_ptr<const void> owner;
    bool claimed{false};
  };
  std::map<Tag, Receipt> receipts;
  Tag receiptCursor{};
  uint64_t nextTicket{0};
  std::map<std::weak_ptr<Root>, uint64_t, std::owner_less<>> roots;
  std::unordered_map<Tag, std::vector<Patch>> past;
  uint64_t state{0};
  uint64_t pulled{0};
  size_t versions{0};
  size_t sweepAt{16};
  size_t removed{0};
  std::weak_ptr<Root> cursor;

  void clearVersions() {
    roots.clear();
    decltype(past){}.swap(past);
    state = pulled = versions = removed = 0;
    sweepAt = 16;
    cursor.reset();
  }

  void sweepReceipts() {
    if (receipts.empty()) return;
    auto it = receipts.upper_bound(receiptCursor);
    if (it == receipts.end()) it = receipts.begin();
    for (size_t i = 0; i < 4 && it != receipts.end(); ++i) {
      receiptCursor = it->first;
      if (!it->second.ticket && it->second.owner.expired()) {
        it = receipts.erase(it);
      } else {
        ++it;
      }
    }
    if (it == receipts.end()) receiptCursor = {};
  }

  bool occupied(Tag tag) {
    auto it = receipts.find(tag);
    if (it == receipts.end()) return false;
    if (it->second.ticket || !it->second.owner.expired()) return true;
    receipts.erase(it);
    return false;
  }

  void reserve(const Patch& selected, uint64_t ticket, const std::shared_ptr<Root>& base) {
    // Charge incoming bursts as well as empty publications. Otherwise a list
    // replacing many tags per commit can outpace a fixed per-commit sweep.
    sweepReceipts();
    // An unidentified source can fence a tag while its root lives, but
    // it can never authorize a setter (claimPreallocPatch below).
    auto owner = selected.emitter;
    if (owner.expired()) owner = base;
    receipts.emplace(selected.tag, Receipt{
        selected.firstSeenCommit, selected.commitIndex, ticket, owner});
  }

  // Delete may have overtaken even the first drain. Do not replace a receipt
  // owned by a JNI frame, or assume the old View is gone just because its
  // JS revision was collected.
  void retire(const Patch& item) {
    if (!item.issued && !item.emitter.expired()) {
      sweepReceipts();
      receipts.try_emplace(item.tag, Receipt{item.firstSeenCommit, 0, 0, item.emitter});
    }
  }

  void noteRemoval(size_t count = 1) {
    removed += std::min(count, std::numeric_limits<size_t>::max() - removed);
  }

  void forget(Tag tag, bool keepInterval = false) {
    auto it = past.find(tag);
    if (it != past.end()) {
      noteRemoval(it->second.size() + (keepInterval ? 0 : 1));
      versions -= it->second.size();
      if (keepInterval) {
        std::vector<Patch>{}.swap(it->second);
      } else {
        past.erase(it);
      }
    }
  }

  // After a peak the roots can die without any further payload changes.
  // Resume by weak owner (never keep an iterator across moves or erases).
  // Acknowledgements and this bounded scan both pay for the next sweep.
  template <typename Waiting>
  void compact(Waiting& waiting) {
    auto pos = roots.upper_bound(cursor);
    if (pos == roots.end()) pos = roots.begin();
    for (size_t i = 0; i < 4 && pos != roots.end(); ++i) {
      if (pos->second < pulled || pos->first.expired()) {
        pos = roots.erase(pos);
        noteRemoval();
      } else {
        cursor = pos++->first;
      }
    }
    if (pos == roots.end()) cursor.reset();
    const size_t size = roots.size() + versions + past.size();
    if (size < sweepAt && removed < std::max<size_t>(8, size / 2)) return;
    cursor.reset();
    removed = 0;
    std::set<uint64_t> live;
    for (auto it = roots.begin(); it != roots.end();) {
      if (it->second < pulled || it->first.expired()) {
        it = roots.erase(it);
      } else {
        if (!past.empty()) live.insert(it->second);
        ++it;
      }
    }
    auto unreachable = [&](const Patch& item) {
      const auto it = live.lower_bound(item.since);
      return it == live.end() || *it >= item.until;
    };
    versions = 0;
    for (auto it = past.begin(); it != past.end();) {
      auto& older = it->second;
      std::erase_if(older, unreachable);
      if (older.capacity() > 2 * older.size()) older.shrink_to_fit();
      versions += older.size();
      auto current = waiting.find(it->first);
      if (older.empty() && current->second.until && unreachable(current->second)) {
        retire(current->second);
        waiting.erase(current);
        it = past.erase(it);
      } else if (older.empty() && !current->second.until) {
        it = past.erase(it);
      } else {
        ++it;
      }
    }
    const size_t retained = roots.size() + versions + past.size();
    const size_t room = std::numeric_limits<size_t>::max() - retained;
    sweepAt = std::max<size_t>(16, retained + std::min(retained, room));
  }

  const Patch* at(const Patch& current, uint64_t version) const {
    if (current.since <= version) {
      return !current.until || version < current.until ? &current : nullptr;
    }
    auto it = past.find(current.tag);
    if (it == past.end()) return nullptr;
    const auto& older = it->second;
    auto next = std::upper_bound(
        older.begin(), older.end(), version,
        [](uint64_t value, const Patch& patch) { return value < patch.since; });
    if (next == older.begin()) return nullptr;
    const auto& match = *std::prev(next);
    return version < match.until ? &match : nullptr;
  }
};

// Only a winning revision may change the queue. The same winner can be
// observed first by a pull and later by the usual finalization hooks.
template <typename Surface, typename Commit>
void publishPreallocPatches(Surface& surface, Commit& commit) {
  auto& waiting = surface.waitingPrealloc;
  if (commit.preallocPublished) return;
  auto& history = surface.preallocHistory;
  history.sweepReceipts();
  if (waiting.empty() && commit.stagedPreallocPatches.empty()) return;
  commit.preallocPublished = true;
  const auto next = history.state + 1;
  auto close = [&](auto& item) {
    if (item.until) return;
    item.until = next;
    history.past.try_emplace(item.tag);
    history.state = next;
  };
  for (auto tag : commit.removedTags) {
    auto it = waiting.find(tag);
    if (it != waiting.end()) close(it->second);
  }
  for (auto& item : commit.stagedPreallocPatches) {
    if (item.generation != surface.preallocTarget.generation) continue;
    // A delayed publication may race the registration or even the pull
    // of a Fabric pair. Its retained emitter also fences tag reuse.
    if constexpr (requires { surface.ownsMountTag(item.tag); }) {
      if (surface.ownsMountTag(item.tag)) continue;
    }
    auto it = waiting.find(item.tag);
    if (item.replaces != 0) {
      if (it == waiting.end() || it->second.until || it->second.commitIndex != item.replaces ||
          it->second.firstSeenCommit != item.firstSeenCommit) {
        continue;
      }
      auto& previous = it->second;
      close(previous);
      if (!item.props || previous.emitter.owner_before(item.emitter) ||
          item.emitter.owner_before(previous.emitter)) continue;
      item.issued = previous.issued;
      item.lifetimeSince = previous.lifetimeSince;
      history.past.at(item.tag).push_back(std::move(previous));
      ++history.versions;
    } else if (it != waiting.end()) {
      // A new numeric tag normally identifies a new family. If it collides
      // with an outstanding life, a pull alone cannot prove Delete reached
      // the UI thread. Never send the new payload to the old View.
      if (it->second.firstSeenCommit != item.firstSeenCommit) close(it->second);
      continue;
    } else {
      if (history.occupied(item.tag)) continue;
      item.lifetimeSince = next;
    }
    if (item.props) {
      item.since = next;
      history.state = next;
      waiting.insert_or_assign(item.tag, std::move(item));
    }
  }
  commit.stagedPreallocPatches.clear();
  if (waiting.empty()) return;
  history.roots.insert_or_assign(commit.resultRoot, history.state);
  history.compact(waiting);
  if (waiting.empty()) history.clearVersions();
}

// Publish preallocation work only. The regular hooks own all other effects.
// Even didCommit can precede pull, and pull itself can precede Insert.
template <bool WithoutDidCommit, typename Surface, typename Root, typename Items>
bool takePulledPreallocPatches(Surface& surface, const Root& base, Items& out) {
  bool staged = false;
  if constexpr (WithoutDidCommit) {
    for (auto& commit : surface.inFlightCommits) {
      if (!commit) continue;
      if (commit->resultRoot.expired()) {
        commit->stagedPreallocPatches.clear();
      } else if (samePreallocOwner(commit->resultRoot, base)) {
        publishPreallocPatches(surface, *commit);
      } else {
        staged |= !commit->stagedPreallocPatches.empty();
      }
    }
  }
  auto& waiting = surface.waitingPrealloc;
  auto& history = surface.preallocHistory;
  auto root = history.roots.find(base);
  if (root != history.roots.end() && root->second >= history.pulled) {
    history.pulled = root->second;
    const auto ticket = ++history.nextTicket;
    for (auto it = waiting.begin(); it != waiting.end();) {
      auto& current = it->second;
      if (current.until && current.until <= history.pulled) {
        history.retire(current);
        history.forget(it->first);
        history.noteRemoval();
        it = waiting.erase(it);
        continue;
      }
      ++it;
      if (current.since <= history.pulled && !current.until) history.forget(current.tag);
      if (current.issued || !current.props) continue;
      if (const auto* selected = history.at(current, history.pulled)) {
        if (history.occupied(current.tag)) continue;
        history.reserve(*selected, ticket, base);
        current.issued = selected->commitIndex;
        out.push_back(*selected);
        out.back().issued = current.issued;
        out.back().ticket = ticket;
        out.back().unresolved = true;
      }
    }
    if (waiting.empty()) history.clearVersions();
  }
  return staged || !waiting.empty();
}

// Called on the UI thread after finding an inserted View, immediately before
// Kotlin binds its identity. No JNI or Fabric call while holding the registry.
template <typename Surface, typename Tag>
uint64_t claimPreallocPatch(Surface& surface, Tag tag, uint64_t generation, uint64_t ticket) {
  if (!ticket || surface.preallocTarget.generation != generation) return 0;
  auto& receipts = surface.preallocHistory.receipts;
  auto receipt = receipts.find(tag);
  if (receipt == receipts.end() || receipt->second.ticket != ticket || receipt->second.claimed) {
    return 0;
  }
  auto it = surface.waitingPrealloc.find(tag);
  if (it == surface.waitingPrealloc.end()) return 0;
  const auto& item = it->second;
  if (item.issued != receipt->second.issued || item.firstSeenCommit != receipt->second.birth ||
      item.emitter.expired() ||
      item.emitter.owner_before(receipt->second.owner) ||
      receipt->second.owner.owner_before(item.emitter)) return 0;
  receipt->second.claimed = true;
  return item.firstSeenCommit;
}

// An outstanding JNI call owns one issue of one node lifetime. A miss keeps
// the latest payload. Once inserted, subsequent updates belong to Fabric.
template <typename Surface, typename Item>
void finishPreallocPatch(Surface& surface, const Item& answer) {
  if (!answer.ticket || surface.preallocTarget.generation != answer.generation) return;
  auto& history = surface.preallocHistory;
  auto receipt = history.receipts.find(answer.tag);
  if (receipt == history.receipts.end() || receipt->second.ticket != answer.ticket ||
      receipt->second.issued != answer.issued || receipt->second.birth != answer.firstSeenCommit) return;
  // A throw after entering the setter is not evidence that the write failed.
  const bool retry = answer.unresolved && !receipt->second.claimed;
  if (retry) {
    history.receipts.erase(receipt);
  } else {
    receipt->second.ticket = 0;
  }
  auto& waiting = surface.waitingPrealloc;
  auto it = waiting.find(answer.tag);
  if (it == waiting.end() || it->second.firstSeenCommit != answer.firstSeenCommit ||
      it->second.issued == 0 || it->second.issued != answer.issued) {
    return;
  }
  if (retry) {
    it->second.issued = 0;
    return;
  }
  history.forget(answer.tag, it->second.until != 0);
  if (it->second.until) {
    // Insert succeeded, but Delete is still pending. Keep just the closed
    // interval as a collision guard until the pull crosses its boundary.
    it->second.props = {};
    it->second.restoredKeys.reset();
    it->second.since = it->second.lifetimeSince;
    return;
  }
  waiting.erase(it);
  history.noteRemoval();
  if (waiting.empty()) history.clearVersions();
}

// Finish exactly once even if JNI throws midway through a batch. Each group
// stays unresolved until its entire reply is accessible without JNI calls.
template <typename Registry, typename Items>
class PreallocBatchGuard final {
 public:
  PreallocBatchGuard(Registry& registry, Items& items) noexcept
      : registry_(registry), items_(items) {}
  PreallocBatchGuard(const PreallocBatchGuard&) = delete;
  PreallocBatchGuard& operator=(const PreallocBatchGuard&) = delete;
  ~PreallocBatchGuard() noexcept { registry_.finishPreallocPatches(items_); }

  void resolve(std::span<const std::size_t> indices, std::span<const int32_t> failed = {}) noexcept {
    for (auto index : indices) items_[index].unresolved = false;
    for (auto local : failed) {
      if (local >= 0 && static_cast<std::size_t>(local) < indices.size()) {
        items_[indices[static_cast<std::size_t>(local)]].unresolved = true;
      }
    }
  }

 private:
  Registry& registry_;
  Items& items_;
};

// Share one JNI call per surface and immutable props payload. A props pointer
// alone cannot establish which surface owns a view.
template <typename Items>
auto groupPreallocPatches(const Items& items) {
  using Surface = decltype(items.front().surfaceId);
  using PropsPtr = decltype(items.front().props.get());
  struct PreallocGroupKey {
    Surface surfaceId{0};
    PropsPtr propsPtr{nullptr};
    uint64_t generation{0};
    uint64_t ticket{0};
    bool operator==(const PreallocGroupKey&) const noexcept = default;
  };
  struct PreallocGroupKeyHash {
    std::size_t operator()(const PreallocGroupKey& k) const noexcept {
      std::size_t h = std::hash<Surface>{}(k.surfaceId);
      h ^= std::hash<PropsPtr>{}(k.propsPtr) + 0x9e3779b9u + (h << 6) + (h >> 2);
      h ^= std::hash<uint64_t>{}(k.generation) + (h << 6) + (h >> 2);
      h ^= std::hash<uint64_t>{}(k.ticket) + (h << 6) + (h >> 2);
      return h;
    }
  };
  struct PreallocGroup {
    Surface surfaceId{0};
    PropsPtr propsPtr{nullptr};
    std::vector<std::size_t> itemIndices;
  };
  std::vector<PreallocGroup> groups;
  std::unordered_map<PreallocGroupKey, std::size_t, PreallocGroupKeyHash> groupByKey;
  groups.reserve(std::min<std::size_t>(items.size(), 32));

  for (std::size_t i = 0; i < items.size(); ++i) {
    const auto& props = items[i].props;
    if (!props || !props->isObject() || props->empty()) {
      continue;
    }
    const PreallocGroupKey key{
        .surfaceId = items[i].surfaceId,
        .propsPtr = props.get(),
        .generation = items[i].generation,
        .ticket = items[i].ticket,
    };
    auto [it, inserted] = groupByKey.emplace(key, groups.size());
    if (inserted) {
      groups.push_back(PreallocGroup{
          .surfaceId = items[i].surfaceId,
          .propsPtr = props.get(),
          .itemIndices = {i},
      });
    } else {
      groups[it->second].itemIndices.push_back(i);
    }
  }

  return groups;
}

} // namespace nucss::rnlite
