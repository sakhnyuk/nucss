#pragma once

#include <atomic>
#include <cstdint>
#include <memory>

#include <react/renderer/components/view/ConcreteViewShadowNode.h>
#include <react/renderer/core/LayoutConstraints.h>
#include <react/renderer/core/LayoutContext.h>
#include <react/renderer/core/LayoutMetrics.h>
#include <react/renderer/core/ShadowNodeTraits.h>
#include <react/renderer/graphics/Size.h>

#include "CssViewProps.h"
#include "CssViewState.h"

namespace facebook::react {

extern const char NucCssViewComponentName[];

// Single Fabric ShadowNode for `@nucss/rn` `<CssView>` (`NucCssView`).
//
// - Appears to Yoga as a measurable leaf (`LeafYogaNode + MeasurableYogaNode`) so contiguous
//   nested `<CssView>` subtrees form a single Rust Taffy island with zero Yoga crossings.
// - Dynamically toggles `FormsView` and `FormsStackingContext` in `initialize()` so layout-only
//   `<CssView>` containers flatten in Fabric just like stock `<View>`.
// - Carries `CssPaint` and `CssMotion` pull wire buffers + revisions and a persistent cross-commit
//   foreign-leaf `CssViewMeasureCache` in `ConcreteState<CssViewState>` (allocated only on island
//   roots).
class CssViewShadowNode final : public ConcreteViewShadowNode<
                                    NucCssViewComponentName,
                                    NucCssViewProps,
                                    NucCssViewEventEmitter,
                                    CssViewState> {
 public:
  using ConcreteViewShadowNode::ConcreteViewShadowNode;

  CssViewShadowNode(
      const ShadowNodeFragment& fragment,
      const ShadowNodeFamily::Shared& family,
      ShadowNodeTraits traits);

  CssViewShadowNode(
      const ShadowNode& sourceShadowNode,
      const ShadowNodeFragment& fragment);

  static ShadowNodeTraits BaseTraits() {
    auto traits = ConcreteViewShadowNode::BaseTraits();
    traits.set(ShadowNodeTraits::Trait::LeafYogaNode);
    traits.set(ShadowNodeTraits::Trait::MeasurableYogaNode);
    return traits;
  }

  static CssViewState initialStateData(
      const Props::Shared& props,
      const ShadowNodeFamily::Shared& family,
      const ComponentDescriptor& componentDescriptor);

  // Creates a new ConcreteState<CssViewState> derived from this node's current state (used by
  // NucRnCommitHook during shadowTreeWillCommit).
  State::Shared makeNextState(CssViewState&& nextData) const;

  // LayoutableShadowNode overrides
  Size measureContent(
      const LayoutContext& layoutContext,
      const LayoutConstraints& layoutConstraints) const override;

  void layout(LayoutContext layoutContext) override;

 protected:
  bool shouldNewRevisionDirtyMeasurement(
      const ShadowNode& sourceShadowNode,
      const ShadowNodeFragment& fragment) const override;

 private:
  void initialize(bool cloneChildrenOnPassthroughFlip = false) noexcept;
  void storeLastMeasuredBorderBox(Size size) const noexcept;
  Size loadLastMeasuredBorderBox(Size fallback) const noexcept;

  struct LastLayoutCache {
    const void* childrenPtr{nullptr};
    const void* propsPtr{nullptr};
    uint64_t layoutVersion{0};
    Size frameSize{-1.0f, -1.0f};
    Float pointScaleFactor{0.0f};
    Float fontSizeMultiplier{0.0f};
    LayoutDirection layoutDirection{LayoutDirection::Undefined};
    bool valid{false};
  };

  static constexpr uint64_t kNoLastMeasuredBorderBox = 0xFFFFFFFFFFFFFFFFULL;

  // Computed in the clone constructor where the true `sourceShadowNode` is available (RN 0.88.1's
  // `YogaLayoutableShadowNode::completeClone` passes `*this` into `shouldNewRevisionDirtyMeasurement`).
  bool measurementInvalidated_{false};
  LastLayoutCache lastLayoutCache_{};
  // Atomic packed `(widthBits << 32) | heightBits` for lock-free, race-free fallback reads during
  // re-entrant nested-island measure. Non-negative finite floats always have sign bit 0, so
  // `kNoLastMeasuredBorderBox` is an unambiguous sentinel.
  mutable std::atomic<uint64_t> lastMeasuredBorderBoxBits_{kNoLastMeasuredBorderBox};
};

} // namespace facebook::react
