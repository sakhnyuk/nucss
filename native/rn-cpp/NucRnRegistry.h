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
#ifdef __ANDROID__
#include "NucRnCommitHook.h"
#endif
#include "NucRnEngineUndo.h"
#include "NucRnFlatTagSet.h"
#include "NucRnMetaBatch.h"
#include "NucRnPendingMeta.h"
#include "NucRnPrealloc.h"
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
  // Every bit CSS has written on this node. A React clone can bring back one that is off now.
  uint64_t everLayoutMask{0};
  uint64_t everVisualMask{0};
  uint64_t everTextMask{0};
  bool forcedNonCollapsable{false};
  uint64_t firstStyledCommit{0};

  void setMasks(uint64_t layout, uint64_t visual, uint64_t text) noexcept {
    appliedLayoutMask = layout;
    appliedVisualMask = visual;
    appliedTextMask = text;
    everLayoutMask |= layout;
    everVisualMask |= visual;
    everTextMask |= text;
  }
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
  facebook::react::Props::Shared baselineProps;
  bool baselineCollapsable{true};
#ifdef __ANDROID__
  bool canStartPrealloc{false};
  bool mountPair{false};
#ifndef NUC_RN_FULL
  uint8_t mirroredBorderPairs{0};
  // Once both Android width setters have been addressed, later inline
  // shorthand changes may need to replace explicit fallback values.
  bool projectedWidthSetters{false};
#endif
#endif
  std::weak_ptr<const facebook::react::Props> lastAppliedProps;
  AppliedStyleState applied;
#ifdef NUC_RN_FULL
  bool hasInlineLayout{false};
  NucRnInlineLayout inlineLayout{};
#endif
};

using PendingPreallocPatch =
    PreallocPatch<facebook::react::SurfaceId, facebook::react::Tag, SharedDynamic>;

using EngineUndoOp = EngineUndoOpT<facebook::react::Tag, CommittedNodeState, SharedTagList>;

struct PendingCommitState {
  uint64_t commitIndex{0};
  uint64_t engineEpoch{0};
  std::weak_ptr<const facebook::react::RootShadowNode> oldRoot;
  std::weak_ptr<const facebook::react::RootShadowNode> resultRoot;
  bool activeInEngine{false};
  // True while the owning thread is between `shadowTreeWillCommit` and `shadowTreeDidCommit`
  // (RN 0.88.2 in the tested range). Prevents another thread's `pruneExpiredInFlightLocked` from rolling back a
  // commit whose weak `resultRoot` expired immediately because a later commit hook (e.g.
  // Reanimated) replaced nucss's root with a clone.
  bool awaitingDidCommit{false};
#ifdef __ANDROID__
  bool preallocPublished{false};
  std::unordered_map<facebook::react::Tag, folly::dynamic> stagedSvgColors;
#endif
  std::chrono::steady_clock::time_point willCommitTime{};
  std::unordered_map<facebook::react::Tag, CommittedNodeState> stagedNodes;
  FlatTagSet newNodeTags;
  // diffWalk visits each tag once. Replay upserts parent-first so the
  // engine recognizes direct foreign leaves when applying inline layout,
  // then restore child lists in the same postorder as the original diff.
  std::vector<facebook::react::Tag> upsertedTags;
  std::vector<facebook::react::Tag> childrenChangedTags;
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
  PendingLayoutFollowUp layoutFollowUp;
  std::vector<facebook::react::Tag> dirtyForeignTags;
  std::vector<facebook::react::Tag> inlineLayoutChangedTags;
  std::vector<std::pair<facebook::react::Tag, uint64_t>> emittedLayoutDirtyTags;
#endif
};

#ifdef NUC_RN_FULL
// Rust invalidates structural changes itself. React content and reentrant
// measurements are visible only to Fabric, so preserve those invalidations
// when reactivating a rolled-back commit.
inline void markForeignLeafDirty(
    NucRnEngine* engine, facebook::react::SurfaceId surfaceId,
    facebook::react::Tag tag, PendingCommitState* pending) {
  nuc_rn_mark_layout_dirty(engine, surfaceId, tag);
  if (pending) pending->dirtyForeignTags.push_back(tag);
}
#endif

struct MotionEventMaskEntry {
  uint32_t mask{0};
  std::weak_ptr<const facebook::react::ShadowNode> nodeWeak;
  bool hasShadowNode{false};
};

#ifdef __ANDROID__
class AndroidMountPairs;
bool supportsAndroidMountPairs();
void revokeAndroidMountPairs(std::shared_ptr<AndroidMountPairs>& pairs);
bool ownsAndroidMountTag(const std::shared_ptr<AndroidMountPairs>& pairs, facebook::react::Tag tag);
void captureAndroidMount(
    uint64_t binding, const facebook::react::ShadowNode& node,
    const facebook::react::ShadowNode* previous,
    const std::function<std::vector<std::string>()>& keys);

struct PreallocTarget {
  std::weak_ptr<const facebook::react::MountingCoordinator> mountingCoordinator;
  uint64_t generation{0};
};
#endif

struct SurfaceState {
#ifdef __ANDROID__
  std::unordered_map<facebook::react::Tag, folly::dynamic> svgReactColors;
  PreallocTarget preallocTarget;
  std::shared_ptr<AndroidMountPairs> mountPairs;
  bool ownsMountTag(facebook::react::Tag tag) const {
    return ownsAndroidMountTag(mountPairs, tag);
  }
  PreallocHistory<const facebook::react::RootShadowNode, PendingPreallocPatch> preallocHistory;
  std::unordered_map<facebook::react::Tag, PendingPreallocPatch> waitingPrealloc;
#endif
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
  bool fontAliasesDirty{false};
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

// Regular, bold, italic, bold italic. An empty slot has no declared face.
using FontFaces = std::array<std::string, 4>;
using FontAliases = std::unordered_map<std::string, FontFaces>;

class NucRnRegistry {
 public:
  static NucRnRegistry& instance();

  std::mutex& mutex() { return registryMutex_; }
  NucRnEngine* engineLocked();

  // Resets session state on JS reload / clean reinstall.
  void resetForNewSession();

  // Stylesheet, root attrs, environment.
  bool setStylesheet(
      const uint8_t* bytes,
      size_t len,
      std::string* outError = nullptr,
      FontAliases aliases = {});
  // As with the rest of the style patch, the commit hook holds registryMutex_.
  std::string fontFamilyLocked(const NucRnStylePatch& patch) const;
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
#ifdef NUC_RN_FULL
  PendingCommitState* activateLayoutCommitLocked(facebook::react::SurfaceId surfaceId);
#endif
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
  // Returns whether the winner requested a follow-up. Dispatch after unlocking.
  [[nodiscard]] bool finalizePendingCommitLocked(
      facebook::react::SurfaceId surfaceId,
      SurfaceState& surface,
      size_t inFlightIdx,
      std::vector<facebook::react::Tag>& outSvgInvalidations,
      std::vector<facebook::react::Tag>* outRemovedMotionTags = nullptr);

  // Surface lifecycle.
  void onSurfaceUnmounted(facebook::react::SurfaceId surfaceId);

#ifdef __ANDROID__
  static constexpr bool needsPulledPrealloc =
      !HasShadowTreeDidCommit<facebook::react::UIManagerCommitHook>::value;
  void bindPreallocTargetLocked(
      facebook::react::SurfaceId id, SurfaceState& surface,
      const std::weak_ptr<const facebook::react::MountingCoordinator>& mountingCoordinator);
  void clearPreallocTargetLocked(facebook::react::SurfaceId id, SurfaceState& surface);
  void notePreallocLocked(facebook::react::SurfaceId id, const SurfaceState& surface) {
    preallocTargets_.insert_or_assign(id, surface.preallocTarget);
    hasPendingPrealloc_.store(true, std::memory_order_release);
  }
  bool hasPendingPreallocPatches() const noexcept {
    return hasPendingPrealloc_.load(std::memory_order_acquire);
  }
  std::vector<PendingPreallocPatch> drainPreallocPatches();
  uint64_t claimPrealloc(facebook::react::SurfaceId surfaceId, facebook::react::Tag tag,
                         uint64_t generation, uint64_t ticket);
  void finishPreallocPatches(const std::vector<PendingPreallocPatch>& items);
#endif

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
#ifdef __ANDROID__
  std::atomic<uint64_t> mountBinding{0};
#endif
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
  FontAliases fontAliases_;
  std::unordered_map<std::string, std::string> rootAttrs_;
  NucRnEnvironment env_{};
  bool envInitialized_{false};

  std::deque<CommitMetricsSample> metricsRing_;
  static constexpr size_t kMaxMetricsSamples = 512;

  std::atomic<uint32_t> sheetWatchedStates_{0};
  std::atomic<bool> disableSkip_{false};

  static constexpr size_t kMaxPureMetaInternEntries = 2048;
  std::unordered_map<PureMetaInternKey, SharedNodeMeta, PureMetaInternKeyHash, PureMetaInternKeyEqual>
      pureMetaIntern_;
  ClassMetaTable<SharedNodeMeta> classMetaTable_;
#ifdef __ANDROID__
  // Protected by registryMutex_. Only surfaces with outstanding work need a root snapshot.
  std::unordered_map<facebook::react::SurfaceId, PreallocTarget> preallocTargets_;
  uint64_t nextPreallocGeneration_{0}; // Never reset on session change.
  std::atomic<bool> hasPendingPrealloc_{false};
#endif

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
