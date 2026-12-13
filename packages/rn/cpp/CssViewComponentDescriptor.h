#pragma once

#include <react/renderer/core/ConcreteComponentDescriptor.h>

#include "CssViewShadowNode.h"

namespace facebook::react {

class CssViewComponentDescriptor final
    : public ConcreteComponentDescriptor<CssViewShadowNode> {
 public:
  using ConcreteComponentDescriptor<CssViewShadowNode>::ConcreteComponentDescriptor;

  // Defer `ConcreteState<CssViewState>` allocation until a view actually needs Taffy layout,
  // `CssPaint`, `CssMotion`, `display: contents`, or explicit `z-index`. Matches stock `View`
  // (`StateData`) so `YogaPassthrough + NativePaint` views pay zero state allocation and zero
  // `UpdateState` mount items.
  State::Shared createInitialState(
      const Props::Shared& /*props*/,
      const ShadowNodeFamily::Shared& /*family*/) const override {
    return nullptr;
  }

  // Guard against `mostRecentState == nullptr` when `createInitialState` returned `nullptr`.
  // The very first `ConcreteState<CssViewState>` for a family is constructed via
  // `CssViewShadowNode::makeNextState`, which holds the family's `ShadowNodeFamily::Shared`.
  State::Shared createState(
      const ShadowNodeFamily& family,
      const StateData::Shared& data) const override {
    auto mostRecent = family.getMostRecentState();
    if (!mostRecent) {
      return nullptr;
    }
    return std::make_shared<const facebook::react::ConcreteState<CssViewState>>(
        std::static_pointer_cast<const CssViewState>(data), *mostRecent);
  }
};

} // namespace facebook::react
