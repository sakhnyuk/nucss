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

// Called without the registry mutex, after Fabric has published the root.
void scheduleCssViewFollowUpCommit(SurfaceId surfaceId);

// Single Fabric ShadowNode for `@nucss/rn` `<CssView>` (`NucCssView`).
//
// - Starts as a standard Yoga container (`YogaPassthrough`, `state_ == nullptr`) so simple flex
//   and block views match stock `<View>` with zero `ConcreteState` allocation and zero Yoga
//   leaf-to-container churn.
// - Switches into measurable-leaf Taffy mode (`LeafYogaNode + MeasurableYogaNode`) on demand when
//   a subtree requires full CSS layout, forming contiguous Rust Taffy islands without Yoga
//   crossings.
// - Dynamically toggles `FormsView` and `FormsStackingContext` in `initialize()` so layout-only
//   `<CssView>` containers flatten in Fabric just like stock `<View>`.
// - Lazily materializes `ConcreteState<CssViewState>` for `CssPaint`, `CssMotion`, Taffy islands,
//   `display: contents`, and explicit `z-index`.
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
    return ConcreteViewShadowNode::BaseTraits();
  }

  static CssViewState initialStateData(
      const Props::Shared& props,
      const ShadowNodeFamily::Shared& family,
      const ComponentDescriptor& componentDescriptor);

  // Null-safe accessor: returns `CssViewState::defaultPassthrough()` when `state_ == nullptr`.
  const CssViewState& stateDataOrDefault() const noexcept;

  // Creates a new `ConcreteState<CssViewState>` derived from this node's current state, or from
  // `family_` when materializing the first state for a lazy `state_ == nullptr` node.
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
  void assignStateData(CssViewState&& nextData);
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

  // Weak reference to this node's family so lazy `ConcreteState<CssViewState>` materialization
  // (`state_ == nullptr -> ConcreteState`) works through public `ConcreteState(data, family)` API.
  ShadowNodeFamily::Weak familyWeak_;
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
