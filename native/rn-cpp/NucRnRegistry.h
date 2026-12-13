#pragma once

#include <array>
#include <atomic>
#include <chrono>
#include <cstdint>
#include <deque>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include <folly/dynamic.h>
#include <react/renderer/components/root/RootShadowNode.h>
#include <react/renderer/core/Props.h>
#include <react/renderer/core/ReactPrimitives.h>
#include <react/renderer/core/ShadowNode.h>

#include "nucss_rn.h"
#include "NucRnEngineUndo.h"
#include "NucRnFlatTagSet.h"
#include "NucRnMetaBatch.h"
#include "NucRnPendingMeta.h"
#include "NucRnPhaseMetrics.h"
#include "NucRnPureMetaIntern.h"
#ifdef NUC_RN_FULL
#include "NucRnCssViewLogic.h"
#endif
/* === rn-js-api === */
#include "NucRnValues.h"
/* === /rn-js-api === */

namespace nucss::rnlite {

// Mirrors NucInlineFlag in packages/rn-lite/src/nativeRuntime.ts.
enum NucInlineFlagBits : uint32_t {
  kInlineFlagNone = 0u,
  kInlineFlagExplicitColor = 1u << 0,
  kInlineFlagHasInlineStyle = 1u << 1,
  kInlineFlagHasDisabledProp = 1u << 2,
  kInlineFlagDisabled = 1u << 3,
  kInlineFlagInert = 1u << 4,
  /* === rn-targets-states === */
  kInlineFlagChecked = 1u << 5,
  kInlineFlagInvalid = 1u << 6,
  kInlineFlagHasChangeHandler = 1u << 7,
  /* === /rn-targets-states === */
  kInlineFlagPristinePure = 1u << 8,
  kInlineFlagPristineDefaultText = 1u << 9,
  kInlineFlagPristineTextSigShift = 10u,
  kInlineFlagPristineTextSigMask = 0x3Fu << 10u,
  kInlineFlagDerivedInlineKeys = 1u << 16,
};

// Marks `inlineStyleKeys` as a change to the keys of a node whose keys were derived from its Fabric props:
// `~+key,-key`. See `NucInlineFlag.DerivedInlineKeys` in packages/rn-lite/src/nativeRuntime.ts.
constexpr char kInlineKeysDeltaPrefix = '~';

// Applies a `+key,-key` list to a comma-separated key list.
std::string applyInlineKeysDelta(const std::string& keys, std::string_view delta);

/* === rn-targets-states === */
constexpr uint32_t kJsxManagedStateMask =
    NUC_RN_STATE_DISABLED | NUC_RN_STATE_CHECKED | NUC_RN_STATE_INVALID;
/* === /rn-targets-states === */

// Owned copy of NucRnStylePatch with heap storage for variable-length slices.
struct OwnedStylePatch {
  NucRnStylePatch patch{};
  std::string fontFamily;
  std::vector<NucRnTransformOp> transforms;
  std::vector<NucRnBoxShadow> boxShadows;
  std::vector<NucRnFilterOp> filters;

  OwnedStylePatch() = default;
  explicit OwnedStylePatch(const NucRnStylePatch& src);
  OwnedStylePatch(const OwnedStylePatch& other);
  OwnedStylePatch& operator=(const OwnedStylePatch& other);
  OwnedStylePatch(OwnedStylePatch&& other) noexcept;
  OwnedStylePatch& operator=(OwnedStylePatch&& other) noexcept;

  void rebindPointers() noexcept;
};

struct InlineStyleMasks {
  uint64_t layoutMask{0};
  uint64_t visualMask{0};
  uint64_t textMask{0};
};

struct NodeMeta {
  std::string className;
  std::string attrsEncoded;
  std::string inlineVarsEncoded;
  uint32_t inlineFlags{0};
  std::string inlineStyleKeys;
  InlineStyleMasks inlineMasks{};
  uint64_t version{0};
};

using SharedNodeMeta = std::shared_ptr<const NodeMeta>;
using SharedTagList = std::shared_ptr<const std::vector<facebook::react::Tag>>;
using SharedDynamic = std::shared_ptr<const folly::dynamic>;

inline const SharedNodeMeta& emptyNodeMeta() {
  static const SharedNodeMeta kEmpty = std::make_shared<const NodeMeta>();
  return kEmpty;
}

inline const SharedTagList& emptyChildrenList() {
  static const SharedTagList kEmpty = std::make_shared<const std::vector<facebook::react::Tag>>();
  return kEmpty;
}

using PendingNodeMetaIndex =
    PendingMetaIndex<facebook::react::ShadowNode, facebook::react::Props, SharedNodeMeta>;

struct LatestJsMetaEntry {
  std::weak_ptr<const facebook::react::ShadowNode> nodeWeak;
  bool hasShadowNode{false};
  SharedNodeMeta meta{emptyNodeMeta()};
};

struct AppliedStyleState {
  uint64_t styleHash{0};
  uint64_t appliedLayoutMask{0};
  uint64_t appliedVisualMask{0};
  uint64_t appliedTextMask{0};
  bool forcedNonCollapsable{false};
  uint64_t firstStyledCommit{0};
};

struct CommittedNodeState {
  facebook::react::Tag parent{0};
  uint32_t componentKind{NUC_RN_KIND_VIEW};
  std::string componentName;
  std::string shadowNativeId;
  SharedTagList children{emptyChildrenList()};
  SharedNodeMeta meta{emptyNodeMeta()};
  uint64_t syncedMetaVersion{0};
  uint64_t firstSeenCommit{0};
  uint64_t lastUpdatedCommit{0};
  facebook::react::Props::Shared baselineProps;
  bool baselineCollapsable{true};
  std::weak_ptr<const facebook::react::Props> lastAppliedProps;
  AppliedStyleState applied;
#ifdef NUC_RN_FULL
  bool hasInlineLayout{false};
  NucRnInlineLayout inlineLayout{};
#endif
};

struct PendingPreallocPatch {
  facebook::react::SurfaceId surfaceId{0};
  facebook::react::Tag tag{0};
  uint64_t commitIndex{0};
  uint8_t retries{0};
  SharedDynamic props;
};

using EngineUndoOp = EngineUndoOpT<facebook::react::Tag, CommittedNodeState, SharedTagList>;

struct PendingCommitState {
  uint64_t commitIndex{0};
  uint64_t engineEpoch{0};
  std::weak_ptr<const facebook::react::RootShadowNode> oldRoot;
  std::weak_ptr<const facebook::react::RootShadowNode> resultRoot;
  bool activeInEngine{false};
  // True while the owning thread is between `shadowTreeWillCommit` and `shadowTreeDidCommit`
  // (RN 0.87+). Prevents another thread's `pruneExpiredInFlightLocked` from rolling back a
  // commit whose weak `resultRoot` expired immediately because a later commit hook (e.g.
  // Reanimated) replaced nucss's root with a clone.
  bool awaitingDidCommit{false};
  std::chrono::steady_clock::time_point willCommitTime{};
  std::unordered_map<facebook::react::Tag, CommittedNodeState> stagedNodes;
  FlatTagSet newNodeTags;
  FlatTagSet upsertedTags;
  FlatTagSet childrenChangedTags;
  /* === rn-targets-states === */
  std::unordered_map<facebook::react::Tag, uint32_t> jsxStateChanges;
  std::unordered_set<facebook::react::Tag> stagedPointerAutoOverrideTags;
  std::unordered_set<facebook::react::Tag> stagedPointerBoxNonePromotedTags;
  bool pointerPromotionUpdated{false};
  /* === /rn-targets-states === */
  FlatTagSet removedTags;
  PendingNodeMetaIndex::ConsumeList consumedPendingMeta;
  std::vector<PendingPreallocPatch> stagedPreallocPatches;
  std::vector<facebook::react::Tag> stagedSvgInvalidations;
  std::vector<EngineUndoOp> undoOps;
  FlatTagSet emittedPatchTags;
  uint64_t motionTxnId{0};
#ifdef NUC_RN_FULL
  // CssView motion revisions copied into CssViewState during shadowTreeWillCommit or layout();
  // acknowledged in finalizePendingCommitLocked once the speculative commit wins Fabric
  // (zero loss on rollback).
  std::vector<std::pair<facebook::react::Tag, uint64_t>> stagedMotionAcks;
  FlatTagSet inlineLayoutChangedTags;
  std::vector<std::pair<facebook::react::Tag, uint64_t>> emittedLayoutDirtyTags;
#endif
};

struct MotionEventMaskEntry {
  uint32_t mask{0};
  std::weak_ptr<const facebook::react::ShadowNode> nodeWeak;
  bool hasShadowNode{false};
};

struct SurfaceState {
  std::unordered_map<facebook::react::Tag, CommittedNodeState> committedNodes;
  PendingNodeMetaIndex pendingMeta;
  std::unordered_map<facebook::react::Tag, LatestJsMetaEntry> latestJsMetaByTag;
  std::unordered_map<facebook::react::Tag, uint32_t> stateBits;
  std::unordered_set<facebook::react::Tag> activeTags;
  facebook::react::Tag focusedTag{0};
  /* === rn-targets-states === */
  std::unordered_set<facebook::react::Tag> hoveredTags;
  std::unordered_set<facebook::react::Tag> pointerAutoOverrideTags;
  std::unordered_set<facebook::react::Tag> pointerBoxNonePromotedTags;
  /* === /rn-targets-states === */

  // Concurrent speculative commits on this surface, matched by resultRoot.
  std::vector<std::unique_ptr<PendingCommitState>> inFlightCommits;
  // Tags whose speculative CSS patches were rolled back and must be re-evaluated/reset.
  std::unordered_set<facebook::react::Tag> pendingReapplyTags;
  // Motion event subscriptions per tag (`NucRnMotionEventKind` bitmask) with weak ShadowNode
  // tracking so discarded concurrent renders can be swept and cleaned up in JS.
  std::unordered_map<facebook::react::Tag, MotionEventMaskEntry> motionEventMasks;
  uint64_t engineEpoch{0};
  bool needsEngineCommit{false};
  // Entries visited by `onSetNodeMeta` sweeps of the pending metadata maps since the last commit.
  uint64_t pendingMetaSweepIterations{0};
#ifdef NUC_RN_FULL
  // CssView tags whose layout transition stepped in Rust and need enclosing island relayout
  // without props cloning or inner-node state updates (per-tag monotonic generation prevents
  // a finalized commit from clearing a newer concurrent motion tick).
  PendingLayoutDirtyQueue pendingLayoutDirtyTags;
  // Maj-1: Bounded per-island re-entrant convergence tracker (resets on input change / convergence
  // and cleans up on node removal).
  CssViewReentrantTracker reentrantTracker;
#endif
};

struct CommitMetricsSample {
  uint64_t commitIndex{0};
  facebook::react::SurfaceId surfaceId{0};
  uint32_t totalNodes{0};
  uint32_t visitedNodes{0};
  uint32_t skippedSubtrees{0};
  uint32_t changedNodes{0};
  uint32_t propsCloned{0};
  uint32_t fastPathCloned{0};
  double totalUs{0.0};
  double diffWalkUs{0.0};
  double engineUs{0.0};
  double cloneUs{0.0};
  bool wasSkippedFastPath{false};
  uint32_t newNodes{0};
  uint32_t removedNodes{0};
  uint32_t upsertedNodes{0};
  uint32_t undoOps{0};
  uint64_t pendingMetaSweepIterations{0};
  // Layout of this commit (`CssView` measure / layout); filled only while phase metrics are enabled.
  bool hasLayout{false};
  LayoutPhaseCounters layout{};
};

struct RuntimeMetricsSnapshot {
  uint32_t abiVersion{NUC_RN_ABI_VERSION};
  uint32_t ruleCount{0};
  uint32_t surfaceCount{0};
  uint32_t nodeCount{0};
  uint32_t metaCount{0};
  uint64_t lastCommitLayoutChanged{0};
  std::vector<CommitMetricsSample> lastCommits;
};

// How a `<CssView>` (`@nucss/rn`) stands in the newest committed shadow tree: whether it holds a
// `CssViewState` (`nullptr` until CssPaint, CssMotion, or Taffy needs one), the layout and paint
// modes of that state, the engine's `display: block` passthrough flag, and Fabric's `FormsView`.
struct CssViewInspection {
  bool hasState{false};
  bool yogaPassthrough{false};
  bool yogaBlock{false};
  bool nativePaint{false};
  bool islandRoot{false};
  bool formsView{false};
};

struct NodeInspection {
  bool found{false};
  facebook::react::Tag tag{0};
  facebook::react::SurfaceId surfaceId{0};
  std::string componentName;
  std::string className;
  std::string attrsEncoded;
  std::string inlineStyleKeys;
  uint32_t inlineFlags{0};
  std::string shadowNativeId;
  std::optional<std::string> platformNativeId;
  uint64_t presentLayoutMask{0};
  uint64_t presentVisualMask{0};
  uint64_t presentTextMask{0};
  uint64_t appliedVisualMask{0};
  uint32_t watchedStates{0};
  uint32_t backgroundColor{0};
  uint32_t color{0};
  uint32_t tintColor{0};
  bool forcedNonCollapsable{false};
  uint64_t firstSeenCommit{0};
  uint64_t firstStyledCommit{0};
  // Set for a `<CssView>` found in the newest committed shadow tree (`@nucss/rn` only).
  std::optional<CssViewInspection> cssView;
};

using PlatformNativeIdInspector =
    std::function<std::optional<std::string>(facebook::react::SurfaceId, facebook::react::Tag)>;

uint32_t classifyComponent(const char* componentName);
InlineStyleMasks computeInlineStyleMasks(const std::string& inlineStyleKeys, uint32_t inlineFlags);
void decodeFlatMapIntoAttrs(
    const std::string& encoded,
    std::vector<NucRnAttr>& outAttrs);

class NucRnRegistry {
 public:
  static constexpr uint8_t kMaxPreallocRetries = 8;

  static NucRnRegistry& instance();

  std::mutex& mutex() { return registryMutex_; }
  NucRnEngine* engineLocked();

  // Resets session state on JS reload / clean reinstall.
  void resetForNewSession();

  // Stylesheet, root attrs, environment.
  bool setStylesheet(const uint8_t* bytes, size_t len, std::string* outError = nullptr);
  bool setRootAttr(const std::string& key, const std::optional<std::string>& value);
  bool setEnvironment(
      float width,
      float height,
      float scale,
      float fontScale,
      bool dark);
  bool setSafeAreaInsets(float top, float right, float bottom, float left);

  // B1 metadata registration bound to a specific ShadowNode revision.
  struct FastNodeMetaBatchItem {
    facebook::react::Tag tag{0};
    facebook::react::SurfaceId surfaceId{0};
    uint64_t jsRevision{0};
    std::shared_ptr<const facebook::react::ShadowNode> shadowNode;
    uint32_t classId{0};
    int32_t inlineFlags{0};
  };

  void onSetNodeMeta(
      facebook::react::Tag tag,
      facebook::react::SurfaceId surfaceId,
      uint64_t jsRevision,
      const std::shared_ptr<const facebook::react::ShadowNode>& shadowNode,
      const std::optional<std::string>& className,
      const std::optional<std::string>& attrsEncoded,
      const std::optional<std::string>& inlineVarsEncoded,
      int32_t inlineFlags,
      const std::optional<std::string>& inlineStyleKeys);

  bool onSetNodeMetaBatch(
      size_t expectedBaseClassId,
      bool replaceTable,
      const std::vector<std::string>& newClasses,
      std::vector<FastNodeMetaBatchItem>&& items);

  // Interactive states (return true if a ShadowTree commit is needed for surfaceId).
  bool setNodeStateLocked(
      facebook::react::SurfaceId surfaceId,
      facebook::react::Tag tag,
      uint32_t stateBits,
      bool bumpEngineEpoch = true);
  bool setActivePathLocked(
      facebook::react::SurfaceId surfaceId,
      facebook::react::Tag leafTag,
      bool active);
  bool setActiveTagsLocked(
      facebook::react::SurfaceId surfaceId,
      const std::vector<facebook::react::Tag>& activeTags);
  bool clearActiveSurfaceLocked(facebook::react::SurfaceId surfaceId);
  bool setFocusedNodeLocked(
      facebook::react::SurfaceId surfaceId,
      facebook::react::Tag oldTag,
      facebook::react::Tag newTag);
  /* === rn-targets-states === */
  bool setHoverTagsLocked(
      facebook::react::SurfaceId surfaceId,
      const std::vector<facebook::react::Tag>& hoverTags);
  bool setHoverPathLocked(
      facebook::react::SurfaceId surfaceId,
      facebook::react::Tag leafTag,
      bool hovered);
  bool clearHoverSurfaceLocked(facebook::react::SurfaceId surfaceId);
  bool toggleCheckedIfSwitchWithHandlerLocked(
      facebook::react::SurfaceId surfaceId,
      facebook::react::Tag tag);
  bool reclassifyComponentLocked(const std::string& componentName, uint32_t newKind);
  /* === /rn-targets-states === */

  // Engine undo / replay / commit finalization helpers (called under registryMutex_).
  // `freshInsert`: the commit inserts `tag`, so the engine creates the node without inline layout.
  // Rollback and replay pass false: there the engine may hold a previous inline layout to clear.
  void upsertNodeInEngineLocked(
      facebook::react::SurfaceId surfaceId,
      facebook::react::Tag tag,
      const CommittedNodeState& node,
      bool freshInsert = false);
  void rollbackCommitEngineOpsLocked(
      facebook::react::SurfaceId surfaceId,
      SurfaceState& surface,
      PendingCommitState& commit);
  void replayCommitEngineOpsLocked(
      facebook::react::SurfaceId surfaceId,
      SurfaceState& surface,
      const PendingCommitState& commit);
  void pruneExpiredInFlightLocked(
      facebook::react::SurfaceId surfaceId,
      SurfaceState& surface);
  void finalizePendingCommitLocked(
      facebook::react::SurfaceId surfaceId,
      SurfaceState& surface,
      size_t inFlightIdx,
      std::vector<facebook::react::Tag>& outSvgInvalidations,
      std::vector<facebook::react::Tag>* outRemovedMotionTags = nullptr);

  // Surface lifecycle.
  void onSurfaceUnmounted(facebook::react::SurfaceId surfaceId);

  // Android preallocation patch queue (leaf mutex preallocMutex_).
  void publishPreallocPatchesLocked(
      facebook::react::SurfaceId surfaceId,
      std::vector<PendingPreallocPatch>&& patches,
      const FlatTagSet& evictedTags);
  bool hasPendingPreallocPatches() const noexcept {
    return hasPendingPrealloc_.load(std::memory_order_acquire);
  }
  std::vector<PendingPreallocPatch> drainPreallocPatches();
  void requeueUnresolvedPreallocPatches(std::vector<PendingPreallocPatch>&& unresolved);

  // iOS SVG invalidation queue (leaf mutex svgInvalidationMutex_).
  void enqueueSvgInvalidations(
      facebook::react::SurfaceId surfaceId,
      const std::vector<facebook::react::Tag>& tags);
  std::vector<std::pair<facebook::react::SurfaceId, facebook::react::Tag>> drainSvgInvalidations();

  // Metrics & diagnostics.
  void recordMetricsLocked(const CommitMetricsSample& sample);
  // Adds layout counters to the recorded sample of `commitIndex` (no-op when it left the ring).
  void attachLayoutCountersLocked(uint64_t commitIndex, const LayoutPhaseCounters& counters);
  RuntimeMetricsSnapshot getMetricsSnapshot();
  void resetMetrics();
  NodeInspection inspectNode(
      facebook::react::Tag tag,
      std::optional<facebook::react::SurfaceId> surfaceId,
      const PlatformNativeIdInspector& platformInspector);

  uint32_t sheetWatchedStates() const noexcept {
    return sheetWatchedStates_.load(std::memory_order_acquire);
  }
  bool isDisableSkip() const noexcept {
    return disableSkip_.load(std::memory_order_relaxed);
  }
  void setDisableSkip(bool disable) noexcept {
    disableSkip_.store(disable, std::memory_order_relaxed);
  }

  /* === rn-js-api === */
  struct RootVarSetResult {
    bool accepted{false};
    bool changed{false};
  };

  bool setRootClasses(const std::string& classes);
  RootVarSetResult setRootVar(const std::string& name, const std::optional<std::string>& value);
  // Returns { accepted (valid count), shouldCommit (active scheme changed) }.
  std::pair<bool, bool> setColorRoles(bool dark, const uint32_t* argbRoles, size_t count);
  bool setAccessibility(
      std::optional<bool> reducedMotion,
      std::optional<bool> highContrast);
  bool isDark() const noexcept {
    return dark_.load(std::memory_order_acquire);
  }
  ComputedVarResult queryVar(
      std::optional<facebook::react::SurfaceId> surfaceId,
      facebook::react::Tag tag,
      const std::string& name);
  /* === /rn-js-api === */

  // Accessed under registryMutex_ by NucRnCommitHook.
  std::unordered_map<facebook::react::SurfaceId, SurfaceState> surfaces_;
  uint64_t commitCounter_{0};
  uint64_t metaVersionCounter_{0};

 private:
  NucRnRegistry();
  ~NucRnRegistry();

  void ensureEngineLocked();
  void applyEnvironmentLocked();
  void replaySessionToEngineLocked();
  SharedNodeMeta internPureMetaLocked(std::string_view className, uint32_t inlineFlags);
  void onSetNodeMetaLocked(
      SurfaceState& surface,
      facebook::react::Tag tag,
      uint64_t jsRevision,
      const std::shared_ptr<const facebook::react::ShadowNode>& shadowNode,
      const std::optional<std::string>& className,
      const std::optional<std::string>& attrsEncoded,
      const std::optional<std::string>& inlineVarsEncoded,
      int32_t inlineFlags,
      const std::optional<std::string>& inlineStyleKeys);
  void upsertNodeInEngineWithSurfaceLocked(
      facebook::react::SurfaceId surfaceId,
      const SurfaceState* surface,
      facebook::react::Tag tag,
      const CommittedNodeState& node,
      bool freshInsert = false);

  std::mutex registryMutex_;
  NucRnEngine* engine_{nullptr};
  std::vector<uint8_t> lastStylesheetBytes_;
  std::unordered_map<std::string, std::string> rootAttrs_;
  NucRnEnvironment env_{};
  bool envInitialized_{false};

  std::deque<CommitMetricsSample> metricsRing_;
  static constexpr size_t kMaxMetricsSamples = 512;

  std::atomic<uint32_t> sheetWatchedStates_{0};
  std::atomic<bool> disableSkip_{false};

  // Level-2 leaf mutex: prealloc patches (Android).
  struct StoredPreallocPatch {
    uint64_t commitIndex{0};
    uint8_t retries{0};
    SharedDynamic props;
  };
  static constexpr size_t kMaxPureMetaInternEntries = 2048;
  std::unordered_map<PureMetaInternKey, SharedNodeMeta, PureMetaInternKeyHash, PureMetaInternKeyEqual>
      pureMetaIntern_;
  ClassMetaTable<SharedNodeMeta> classMetaTable_;
  std::mutex preallocMutex_;
  std::unordered_map<
      facebook::react::SurfaceId,
      std::unordered_map<facebook::react::Tag, StoredPreallocPatch>>
      pendingPreallocBySurface_;
  std::atomic<bool> hasPendingPrealloc_{false};

  // Level-2 leaf mutex: SVG cache invalidations (iOS).
  std::mutex svgInvalidationMutex_;
  std::vector<std::pair<facebook::react::SurfaceId, facebook::react::Tag>> pendingSvgInvalidations_;

  /* === rn-js-api === */
  std::string rootClasses_;
  std::unordered_map<std::string, std::string> rootVars_;
  std::array<uint32_t, NUC_RN_COLOR_ROLE_COUNT> colorRolesLight_{};
  bool hasColorRolesLight_{false};
  std::array<uint32_t, NUC_RN_COLOR_ROLE_COUNT> colorRolesDark_{};
  bool hasColorRolesDark_{false};
  bool rootDirty_{false};
  uint32_t lastCommitLayoutChanged_{0};
  std::atomic<bool> dark_{false};
  /* === /rn-js-api === */
};

} // namespace nucss::rnlite
