#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <memory>
#include <unordered_map>
#include <utility>
#include <vector>

namespace nucss::rnlite {

// JS metadata (`setNodeMeta`) waiting for the commit that carries the ShadowNode revision it was
// registered for. Entries are keyed by that exact ShadowNode and, as a fallback for revisions Fabric
// re-clones with the same props (a concurrent State rebase, `cloneNodeWithNewChildren`), by its tag and
// props. The tag is part of the props key because Fabric shares one props object between nodes (every
// node created without props holds `defaultSharedProps()`), so a props pointer alone does not name a node.
//
// Free of Fabric types so the matching, consumption and sweeping rules are unit-tested standalone.
template <typename NodeT, typename PropsT, typename MetaT>
class PendingMetaIndex {
 public:
  struct NodeEntry {
    std::weak_ptr<const NodeT> nodeWeak;
    uint64_t jsRevision{0};
    MetaT meta{};
  };

  struct PropsEntry {
    std::weak_ptr<const PropsT> propsWeak;
    // The revision the metadata was registered for. Shared props (`defaultSharedProps()`) never
    // expire, so an entry is dead once either its props or this node is gone.
    std::weak_ptr<const NodeT> nodeWeak;
    const NodeT* nodePtr{nullptr};
    uint64_t jsRevision{0};
    MetaT meta{};
  };

  struct PropsKey {
    int64_t tag{0};
    const PropsT* props{nullptr};

    bool operator==(const PropsKey&) const = default;
  };

  struct PropsKeyHash {
    size_t operator()(const PropsKey& key) const noexcept {
      const size_t h = std::hash<const PropsT*>{}(key.props);
      return h ^ (std::hash<int64_t>{}(key.tag) + 0x9e3779b97f4a7c15ULL + (h << 6) + (h >> 2));
    }
  };

  // Entries a commit matched; erased once that commit wins (`consume`).
  struct ConsumeList {
    std::vector<const NodeT*> nodes;
    std::vector<PropsKey> props;
  };

  // Sweeps expired entries once if over threshold, pre-reserves buckets for `batchSize` incoming
  // live entries, and raises the sweep thresholds so recording a live batch never performs
  // redundant mid-batch sweeps over newly inserted live nodes.
  void prepareForBatch(size_t batchSize, uint64_t& sweepIterations) {
    if (batchSize == 0) {
      return;
    }
    if (byNode_.size() > nodeSweepAt_) {
      sweepIterations += byNode_.size();
      sweepExpiredNodes();
    }
    if (byProps_.size() > propsSweepAt_) {
      sweepIterations += byProps_.size();
      sweepExpiredProps();
    }
    byNode_.reserve(byNode_.size() + batchSize);
    byProps_.reserve(byProps_.size() + batchSize);
    const size_t nextNodeAt = nextSweepAt(byNode_.size() + batchSize);
    if (nextNodeAt > nodeSweepAt_) {
      nodeSweepAt_ = nextNodeAt;
    }
    const size_t nextPropsAt = nextSweepAt(byProps_.size() + batchSize);
    if (nextPropsAt > propsSweepAt_) {
      propsSweepAt_ = nextPropsAt;
    }
  }

  // Records `meta` for `node` (and its `props`, when non-null). Adds the number of entries visited by
  // opportunistic sweeps of expired entries to `sweepIterations`. A map is swept once it doubles past
  // its size after the previous sweep, so the sweeps cost amortized O(1) per record even while
  // thousands of live entries wait for their commit.
  template <typename TagT>
  void record(
      TagT tag,
      const std::shared_ptr<const NodeT>& node,
      const std::shared_ptr<const PropsT>& props,
      uint64_t jsRevision,
      MetaT meta,
      uint64_t& sweepIterations) {
    if (!node) {
      return;
    }
    if (byNode_.size() > nodeSweepAt_) {
      sweepIterations += byNode_.size();
      sweepExpiredNodes();
    }
    if (props) {
      if (byProps_.size() > propsSweepAt_) {
        sweepIterations += byProps_.size();
        sweepExpiredProps();
      }
      byProps_[PropsKey{static_cast<int64_t>(tag), props.get()}] = PropsEntry{
          .propsWeak = props,
          .nodeWeak = node,
          .nodePtr = node.get(),
          .jsRevision = jsRevision,
          .meta = meta,
      };
    }
    byNode_[node.get()] = NodeEntry{
        .nodeWeak = node,
        .jsRevision = jsRevision,
        .meta = std::move(meta),
    };
  }

  // Finds the metadata registered for `node` (or for a re-cloned revision of `tag` sharing `props`) and notes
  // the matched entries in `consumed`. Returns nullptr when nothing matches; the returned pointer
  // stays valid until the index is next mutated.
  template <typename TagT>
  const MetaT* lookup(
      TagT tag,
      const NodeT* node,
      const std::shared_ptr<const PropsT>& props,
      ConsumeList& consumed) const {
    const PropsKey propsKey{static_cast<int64_t>(tag), props.get()};
    auto nIt = byNode_.find(node);
    if (nIt != byNode_.end() && !nIt->second.nodeWeak.expired()) {
      consumed.nodes.push_back(node);
      if (props) {
        consumed.props.push_back(propsKey);
      }
      return &nIt->second.meta;
    }
    if (!props) {
      return nullptr;
    }
    auto pIt = byProps_.find(propsKey);
    if (pIt != byProps_.end() && !pIt->second.propsWeak.expired() &&
        pIt->second.propsWeak.lock() == props) {
      consumed.props.push_back(propsKey);
      if (pIt->second.nodePtr != nullptr) {
        consumed.nodes.push_back(pIt->second.nodePtr);
      }
      return &pIt->second.meta;
    }
    return nullptr;
  }

  // Erases the entries a winning commit matched, then sweeps expired entries left by discarded
  // concurrent renders.
  void consume(const ConsumeList& consumed) {
    if (!consumed.nodes.empty() && !byNode_.empty()) {
      for (const NodeT* ptr : consumed.nodes) {
        byNode_.erase(ptr);
      }
    }
    if (!consumed.props.empty() && !byProps_.empty()) {
      for (const PropsKey& key : consumed.props) {
        byProps_.erase(key);
      }
    }
    if (byNode_.size() > kCommitSweepThreshold) {
      sweepExpiredNodes();
    }
    if (byProps_.size() > kCommitSweepThreshold) {
      sweepExpiredProps();
    }
    nodeSweepAt_ = nextSweepAt(byNode_.size());
    propsSweepAt_ = nextSweepAt(byProps_.size());
  }

  // Returns oversized bucket arrays after bulk unmounts.
  void shrinkNodeBuckets() {
    auto shrinkMap = [](auto& map) {
      const size_t sz = map.size();
      const size_t threshold = sz * 8 > 128 ? sz * 8 : 128;
      if (map.bucket_count() > threshold) {
        map.rehash(sz * 2 > 16 ? sz * 2 : 16);
      }
    };
    shrinkMap(byNode_);
    shrinkMap(byProps_);
  }

  void clear() {
    byNode_.clear();
    byProps_.clear();
    nodeSweepAt_ = kRecordSweepThreshold;
    propsSweepAt_ = kRecordSweepThreshold;
  }

  size_t nodeCount() const noexcept { return byNode_.size(); }
  size_t propsCount() const noexcept { return byProps_.size(); }
  size_t nodeBucketCount() const noexcept { return byNode_.bucket_count(); }
  size_t propsBucketCount() const noexcept { return byProps_.bucket_count(); }

 private:
  static constexpr size_t kRecordSweepThreshold = 256;
  static constexpr size_t kCommitSweepThreshold = 64;

  static size_t nextSweepAt(size_t liveEntries) noexcept {
    return liveEntries * 2 > kRecordSweepThreshold ? liveEntries * 2 : kRecordSweepThreshold;
  }

  void sweepExpiredNodes() {
    for (auto it = byNode_.begin(); it != byNode_.end();) {
      if (it->second.nodeWeak.expired()) {
        it = byNode_.erase(it);
      } else {
        ++it;
      }
    }
    nodeSweepAt_ = nextSweepAt(byNode_.size());
  }

  void sweepExpiredProps() {
    for (auto it = byProps_.begin(); it != byProps_.end();) {
      if (it->second.propsWeak.expired() || it->second.nodeWeak.expired()) {
        it = byProps_.erase(it);
      } else {
        ++it;
      }
    }
    propsSweepAt_ = nextSweepAt(byProps_.size());
  }

  std::unordered_map<const NodeT*, NodeEntry> byNode_;
  std::unordered_map<PropsKey, PropsEntry, PropsKeyHash> byProps_;
  size_t nodeSweepAt_{kRecordSweepThreshold};
  size_t propsSweepAt_{kRecordSweepThreshold};
};

} // namespace nucss::rnlite
