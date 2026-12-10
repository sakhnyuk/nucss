#pragma once

#include <type_traits>

#include <react/renderer/mounting/ShadowTree.h>
#include <react/renderer/uimanager/UIManagerCommitHook.h>
#include <react/renderer/uimanager/UIManagerMountHook.h>

namespace nucss::rnlite {

namespace detail {
// `fromDidCommit`: called from `shadowTreeDidCommit`, on the thread that ran the commit's hooks.
void finalizeCommittedRoot(
    facebook::react::SurfaceId surfaceId,
    const facebook::react::RootShadowNode::Shared& rootShadowNode,
    bool fromDidCommit) noexcept;
} // namespace detail

template <typename T, typename = void>
struct HasShadowTreeDidCommit : std::false_type {};

template <typename T>
struct HasShadowTreeDidCommit<
    T,
    std::void_t<decltype(&T::shadowTreeDidCommit)>> : std::true_type {};

template <typename Base, bool HasDidCommit>
class NucRnCommitHookBase : public Base {};

template <typename Base>
class NucRnCommitHookBase<Base, true> : public Base {
 public:
  void shadowTreeDidCommit(
      const facebook::react::ShadowTree& shadowTree,
      const facebook::react::RootShadowNode::Shared& rootShadowNode,
      const std::vector<const facebook::react::LayoutableShadowNode*>&
          /*affectedLayoutableNodes*/) noexcept override {
    detail::finalizeCommittedRoot(shadowTree.getSurfaceId(), rootShadowNode, /*fromDidCommit=*/true);
  }
};

class NucRnCommitHook final
    : public NucRnCommitHookBase<
          facebook::react::UIManagerCommitHook,
          HasShadowTreeDidCommit<facebook::react::UIManagerCommitHook>::value> {
 public:
  void commitHookWasRegistered(const facebook::react::UIManager& uiManager) noexcept override;
  void commitHookWasUnregistered(const facebook::react::UIManager& uiManager) noexcept override;

  facebook::react::RootShadowNode::Unshared shadowTreeWillCommit(
      const facebook::react::ShadowTree& shadowTree,
      const facebook::react::RootShadowNode::Shared& oldRootShadowNode,
      const facebook::react::RootShadowNode::Unshared& newRootShadowNode,
      const facebook::react::ShadowTreeCommitOptions& commitOptions) noexcept override;
};

class NucRnMountHook final : public facebook::react::UIManagerMountHook {
 public:
  void shadowTreeDidMount(
      const facebook::react::RootShadowNode::Shared& rootShadowNode,
      facebook::react::HighResTimeStamp mountTime) noexcept override;

  void shadowTreeDidUnmount(
      facebook::react::SurfaceId surfaceId,
      facebook::react::HighResTimeStamp unmountTime) noexcept override;
};

} // namespace nucss::rnlite
