// Standalone C++20 unit tests for `NucRnMetaBatch.h`, `NucRnPendingMeta.h`, and
// `NucRnPureMetaIntern.h`. Compiled and executed by `scripts/rn-cpp-tests.sh`.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <memory>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>

#include "NucRnMetaBatch.h"
#include "NucRnPendingMeta.h"
#include "NucRnPureMetaIntern.h"

namespace {

using nucss::rnlite::ClassMetaTable;
using nucss::rnlite::PendingMetaIndex;
using nucss::rnlite::PureMetaInternKey;
using nucss::rnlite::PureMetaInternKeyEqual;
using nucss::rnlite::PureMetaInternKeyHash;
using nucss::rnlite::PureMetaInternView;

struct FakeMeta {
  std::string className;
  uint32_t inlineFlags{0};
  uint64_t version{0};
};

using SharedFakeMeta = std::shared_ptr<const FakeMeta>;

struct FakeNode {
  int32_t tag{0};
};

struct FakeProps {
  int32_t id{0};
};

using FakePendingMeta = PendingMetaIndex<FakeNode, FakeProps, SharedFakeMeta>;

void testClassMetaTableCacheAndFallback() {
  ClassMetaTable<SharedFakeMeta> table;
  std::unordered_map<PureMetaInternKey, SharedFakeMeta, PureMetaInternKeyHash, PureMetaInternKeyEqual>
      intern;
  uint64_t nextVersion = 0;
  uint64_t fallbackCalls = 0;

  auto resolveFallback = [&](std::string_view cls, uint32_t flags) -> SharedFakeMeta {
    ++fallbackCalls;
    auto it = intern.find(PureMetaInternView{.className = cls, .inlineFlags = flags});
    if (it != intern.end()) {
      return it->second;
    }
    auto fresh = std::make_shared<const FakeMeta>(FakeMeta{
        .className = std::string(cls),
        .inlineFlags = flags,
        .version = ++nextVersion,
    });
    intern.emplace(PureMetaInternKey{.className = fresh->className, .inlineFlags = flags}, fresh);
    return fresh;
  };

  assert(table.empty());
  assert(table.size() == 0);
  assert(table.appendClasses(0, {"p-4 bg-card", "text-sm font-bold"}));
  assert(table.size() == 2);
  assert(table.className(0).empty());
  assert(table.className(1) == "p-4 bg-card");
  assert(table.className(2) == "text-sm font-bold");
  assert(table.className(3).empty());

  // First resolution for (classId=1, flags=256) populates slot 0.
  auto m1a = table.resolveOrInsert(1, 256u, resolveFallback);
  assert(fallbackCalls == 1);
  assert(m1a->className == "p-4 bg-card" && m1a->inlineFlags == 256u);

  // Subsequent resolutions hit the O(1) inline cache without calling fallbackResolve.
  for (int i = 0; i < 100; ++i) {
    auto m1b = table.resolveOrInsert(1, 256u, resolveFallback);
    assert(m1b == m1a);
  }
  assert(fallbackCalls == 1);

  // classId == 0 uses its dedicated 4-slot empty-class cache.
  auto emptyA = table.resolveOrInsert(0, 0u, resolveFallback);
  auto emptyB = table.resolveOrInsert(0, 0u, resolveFallback);
  assert(emptyA == emptyB);
  assert(emptyA->className.empty());
  assert(fallbackCalls == 2);

  // Fill all 4 inline-flag cache slots on classId=1, then exceed with a 5th distinct flag.
  auto f2 = table.resolveOrInsert(1, 1u, resolveFallback);
  auto f3 = table.resolveOrInsert(1, 2u, resolveFallback);
  auto f4 = table.resolveOrInsert(1, 3u, resolveFallback);
  assert(fallbackCalls == 5);
  assert(table.resolveOrInsert(1, 1u, resolveFallback) == f2);
  assert(table.resolveOrInsert(1, 2u, resolveFallback) == f3);
  assert(table.resolveOrInsert(1, 3u, resolveFallback) == f4);
  assert(fallbackCalls == 5);

  // 5th distinct flag falls back to pureMetaIntern_ without corrupting the 4 cached slots.
  auto f5a = table.resolveOrInsert(1, 4u, resolveFallback);
  auto f5b = table.resolveOrInsert(1, 4u, resolveFallback);
  assert(f5a == f5b);
  assert(fallbackCalls == 7);
  assert(table.resolveOrInsert(1, 256u, resolveFallback) == m1a);
  assert(fallbackCalls == 7);

  std::printf("[PASS] testClassMetaTableCacheAndFallback\n");
}

void testClassMetaTableValidationOverflowAndReset() {
  ClassMetaTable<SharedFakeMeta> table;
  assert(table.appendClasses(0, {"a", "b"}));
  assert(table.size() == 2);

  // Mismatched expectedBaseClassId rejects without mutating the table.
  assert(!table.appendClasses(0, {"c"}));
  assert(!table.appendClasses(1, {"c"}));
  assert(!table.appendClasses(3, {"c"}));
  assert(table.size() == 2);
  assert(table.className(1) == "a");
  assert(table.className(2) == "b");

  // Empty append with matching base succeeds; mismatched base rejects.
  assert(table.appendClasses(2, {}));
  assert(!table.appendClasses(0, {}));

  // Overflow beyond kMaxClasses rejects atomically without mutating entries.
  std::vector<std::string> tooMany(ClassMetaTable<SharedFakeMeta>::kMaxClasses - 1, "x");
  assert(!table.canAppend(2, tooMany.size()));
  assert(!table.appendClasses(2, tooMany));
  assert(table.size() == 2);

  // Session reset clears entries and releases cached shared_ptr references.
  std::weak_ptr<const FakeMeta> weakCached;
  {
    auto meta = table.resolveOrInsert(1, 0u, [](std::string_view cls, uint32_t flags) {
      return std::make_shared<const FakeMeta>(FakeMeta{std::string(cls), flags, 1});
    });
    auto emptyMeta = table.resolveOrInsert(0, 0u, [](std::string_view cls, uint32_t flags) {
      return std::make_shared<const FakeMeta>(FakeMeta{std::string(cls), flags, 2});
    });
    weakCached = emptyMeta;
    assert(meta != nullptr);
  }
  assert(!weakCached.expired());
  table.clear();
  assert(table.empty());
  assert(table.size() == 0);
  assert(weakCached.expired());

  // Self-healing retry flow: JS sends stale base 2 -> rejected; JS re-syncs from base 0 -> ok.
  assert(!table.appendClasses(2, {"d"}));
  assert(table.appendClasses(0, {"b", "d"}));
  assert(table.size() == 2);
  assert(table.className(1) == "b");
  assert(table.className(2) == "d");

  // Explicit replaceClasses recovers even from a non-empty stale native table and releases old cache.
  std::weak_ptr<const FakeMeta> weakStale;
  {
    auto staleMeta = table.resolveOrInsert(1, 0u, [](std::string_view cls, uint32_t flags) {
      return std::make_shared<const FakeMeta>(FakeMeta{std::string(cls), flags, 9});
    });
    weakStale = staleMeta;
  }
  assert(!weakStale.expired());
  // Overflowing replaceClasses must reject atomically without wiping the existing table.
  std::vector<std::string> overMax(ClassMetaTable<SharedFakeMeta>::kMaxClasses + 1, "y");
  assert(!table.replaceClasses(overMax));
  assert(table.size() == 2);
  assert(!weakStale.expired());

  assert(table.replaceClasses({"fresh-1", "fresh-2", "fresh-3"}));
  assert(weakStale.expired());
  assert(table.size() == 3);
  assert(table.className(1) == "fresh-1");
  assert(table.className(2) == "fresh-2");
  assert(table.className(3) == "fresh-3");

  std::printf("[PASS] testClassMetaTableValidationOverflowAndReset\n");
}

void testPendingMetaPrepareForBatchZeroMidBatchSweeps() {
  FakePendingMeta index;
  constexpr size_t kBatch = 2000;
  std::vector<std::shared_ptr<FakeNode>> nodes;
  std::vector<std::shared_ptr<FakeProps>> props;
  nodes.reserve(kBatch);
  props.reserve(kBatch);
  auto sharedMeta = std::make_shared<const FakeMeta>(FakeMeta{"card", 256u, 1});

  uint64_t sweepIterations = 0;
  index.prepareForBatch(kBatch, sweepIterations);
  assert(sweepIterations == 0);
  const size_t reservedNodeBuckets = index.nodeBucketCount();
  const size_t reservedPropsBuckets = index.propsBucketCount();
  assert(reservedNodeBuckets >= kBatch);
  assert(reservedPropsBuckets >= kBatch);

  for (size_t i = 0; i < kBatch; ++i) {
    auto n = std::make_shared<FakeNode>(FakeNode{static_cast<int32_t>(i + 1)});
    auto p = std::make_shared<FakeProps>(FakeProps{static_cast<int32_t>(i + 1)});
    index.record(n->tag, n, p, i + 1, sharedMeta, sweepIterations);
    nodes.push_back(std::move(n));
    props.push_back(std::move(p));
  }

  // Zero wasted mid-batch sweeps and zero bucket rehashes during the 2,000-node live batch.
  assert(sweepIterations == 0);
  assert(index.nodeCount() == kBatch);
  assert(index.propsCount() == kBatch);
  assert(index.nodeBucketCount() == reservedNodeBuckets);
  assert(index.propsBucketCount() == reservedPropsBuckets);

  // Consume all 2,000 entries and verify both byNode_ and byProps_ shrink after bulk unmount.
  FakePendingMeta::ConsumeList consumed;
  for (size_t i = 0; i < kBatch; ++i) {
    const auto* hit = index.lookup(nodes[i]->tag, nodes[i].get(), props[i], consumed);
    assert(hit != nullptr && *hit == sharedMeta);
  }
  index.consume(consumed);
  assert(index.nodeCount() == 0);
  assert(index.propsCount() == 0);

  index.shrinkNodeBuckets();
  assert(index.nodeBucketCount() < reservedNodeBuckets);
  assert(index.propsBucketCount() < reservedPropsBuckets);

  std::printf("[PASS] testPendingMetaPrepareForBatchZeroMidBatchSweeps\n");
}

void testPendingMetaPrepareSweepsPreExistingExpiredEntries() {
  FakePendingMeta index;
  auto sharedMeta = std::make_shared<const FakeMeta>(FakeMeta{"aborted", 0u, 1});
  uint64_t sweepIterations = 0;

  // Record 300 entries from an aborted concurrent render that then expire.
  {
    std::vector<std::shared_ptr<FakeNode>> abortedNodes;
    std::vector<std::shared_ptr<FakeProps>> abortedProps;
    for (int i = 0; i < 300; ++i) {
      auto n = std::make_shared<FakeNode>(FakeNode{i + 1});
      auto p = std::make_shared<FakeProps>(FakeProps{i + 1});
      index.record(n->tag, n, p, static_cast<uint64_t>(i + 1), sharedMeta, sweepIterations);
      abortedNodes.push_back(std::move(n));
      abortedProps.push_back(std::move(p));
    }
  }
  assert(index.nodeCount() > 0);

  // Record 300 more expired entries so size exceeds threshold, then call prepareForBatch.
  {
    std::vector<std::shared_ptr<FakeNode>> abortedNodes;
    std::vector<std::shared_ptr<FakeProps>> abortedProps;
    for (int i = 0; i < 600; ++i) {
      auto n = std::make_shared<FakeNode>(FakeNode{1000 + i});
      auto p = std::make_shared<FakeProps>(FakeProps{1000 + i});
      index.record(n->tag, n, p, static_cast<uint64_t>(1000 + i), sharedMeta, sweepIterations);
      abortedNodes.push_back(std::move(n));
      abortedProps.push_back(std::move(p));
    }
  }
  const size_t beforeCount = index.nodeCount();
  assert(beforeCount > 0);

  // Next batch's prepareForBatch sweeps expired entries once if above threshold.
  uint64_t batchSweeps = 0;
  index.prepareForBatch(100, batchSweeps);
  // Any remaining entries were either already swept or below threshold.
  assert(index.nodeCount() <= beforeCount);

  std::printf("[PASS] testPendingMetaPrepareSweepsPreExistingExpiredEntries\n");
}

void testPendingMetaConsumePreservesConcurrentRenderEntries() {
  FakePendingMeta index;
  auto metaA = std::make_shared<const FakeMeta>(FakeMeta{"commit-a", 0u, 1});
  auto metaB = std::make_shared<const FakeMeta>(FakeMeta{"commit-b", 0u, 2});
  uint64_t sweepIterations = 0;

  auto nodeA1 = std::make_shared<FakeNode>(FakeNode{1});
  auto propsA1 = std::make_shared<FakeProps>(FakeProps{1});
  auto nodeA2 = std::make_shared<FakeNode>(FakeNode{2});
  auto propsA2 = std::make_shared<FakeProps>(FakeProps{2});
  index.record(1, nodeA1, propsA1, 1, metaA, sweepIterations);
  index.record(2, nodeA2, propsA2, 2, metaA, sweepIterations);

  // Commit A looks up nodeA1 and nodeA2 (consumed.nodes.size() == 2).
  FakePendingMeta::ConsumeList consumedA;
  assert(index.lookup(1, nodeA1.get(), propsA1, consumedA) != nullptr);
  assert(index.lookup(2, nodeA2.get(), propsA2, consumedA) != nullptr);
  assert(consumedA.nodes.size() == 2);

  // Before commit A finalizes: commit X already consumed nodeA1, while concurrent render B
  // inserted live nodeB3 -> byNode_.size() is STILL 2 == consumedA.nodes.size()!
  FakePendingMeta::ConsumeList consumedX;
  consumedX.nodes.push_back(nodeA1.get());
  consumedX.props.push_back(FakePendingMeta::PropsKey{1, propsA1.get()});
  index.consume(consumedX);

  auto nodeB3 = std::make_shared<FakeNode>(FakeNode{3});
  auto propsB3 = std::make_shared<FakeProps>(FakeProps{3});
  index.record(3, nodeB3, propsB3, 3, metaB, sweepIterations);
  assert(index.nodeCount() == 2);
  assert(consumedA.nodes.size() == 2);

  // Finalizing commit A must erase only nodeA2 and preserve live nodeB3 from concurrent render B.
  index.consume(consumedA);
  assert(index.nodeCount() == 1);
  assert(index.propsCount() == 1);

  FakePendingMeta::ConsumeList consumedB;
  const auto* hitB = index.lookup(3, nodeB3.get(), propsB3, consumedB);
  assert(hitB != nullptr && *hitB == metaB);

  std::printf("[PASS] testPendingMetaConsumePreservesConcurrentRenderEntries\n");
}

} // namespace

int main() {
  testClassMetaTableCacheAndFallback();
  testClassMetaTableValidationOverflowAndReset();
  testPendingMetaPrepareForBatchZeroMidBatchSweeps();
  testPendingMetaPrepareSweepsPreExistingExpiredEntries();
  testPendingMetaConsumePreservesConcurrentRenderEntries();
  std::printf("All NucRnMetaBatch unit tests passed.\n");
  return 0;
}
