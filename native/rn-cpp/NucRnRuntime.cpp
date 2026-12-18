#include "NucRnRuntime.h"

#include <atomic>
#include <cstdio>
#include <memory>
#include <mutex>
#include <utility>

#ifdef __ANDROID__
#include <android/log.h>
#endif

#include <react/renderer/components/root/RootShadowNode.h>
#include <react/renderer/core/ShadowNodeFragment.h>
#include <react/renderer/mounting/ShadowTree.h>
#include <react/renderer/mounting/ShadowTreeRegistry.h>

#include "NucRnCommitHook.h"
#include "NucRnEventListener.h"
#include "NucRnJsi.h"
#include "NucRnMotion.h"
#include "NucRnRegistry.h"
#include "NucRnTargetRegistry.h"
#include "NucRnValues.h"

#ifdef NUC_RN_FULL
#include <vector>

#include "CssViewShadowNode.h"
#endif

namespace nucss::rnlite {

namespace {

using namespace facebook::react;

// Serializes installHooks() and uninstall() without ever being acquired by commit/mount/event
// callbacks or triggerSurfaceCommit (eliminates concurrent install/uninstall races).
std::mutex gLifecycleMutex;

// Independent mutex (Req #4): NEVER held while acquiring registryMutex_
// or invoking UIManager register/unregister/addEventListener/removeEventListener/commit/log.
std::mutex gRuntimeMutex;
std::weak_ptr<UIManager> gUiManager;
std::unique_ptr<NucRnCommitHook> gCommitHook;
std::unique_ptr<NucRnMountHook> gMountHook;
std::shared_ptr<const EventListener> gEventListener;
std::atomic<bool> gHasUiManager{false};

// Leaf mutex for platform callbacks (never held over RN calls or other mutexes).
std::mutex gPlatformMutex;
PlatformDispatchMainFn gDispatchMain;
PlatformNativeIdInspector gNativeIdInspector;
uint64_t gNativeIdInspectorOwner{0};
PlatformSvgInvalidator gSvgInvalidator;
PlatformLogFn gLogger;
PlatformWatchedStatesFn gWatchedStatesListener;
uint64_t gWatchedStatesListenerOwner{0};

void notifyWatchedStates(uint32_t mask) {
  PlatformWatchedStatesFn fn;
  {
    std::lock_guard<std::mutex> lock(gPlatformMutex);
    fn = gWatchedStatesListener;
  }
  if (fn) {
    fn(mask);
  }
}

void uninstallHooksUnderLifecycleLock() {
  std::shared_ptr<UIManager> oldUi;
  std::unique_ptr<NucRnCommitHook> oldCommit;
  std::unique_ptr<NucRnMountHook> oldMount;
  std::shared_ptr<const EventListener> oldListener;

  {
    std::lock_guard<std::mutex> lock(gRuntimeMutex);
    oldUi = gUiManager.lock();
    gUiManager.reset();
    oldListener = std::move(gEventListener);
    oldMount = std::move(gMountHook);
    oldCommit = std::move(gCommitHook);
    gHasUiManager.store(false, std::memory_order_release);
  }

  resetNucRnEventQueue();

  // Req #4: Unregister strictly OUTSIDE gRuntimeMutex (hooks stay alive until unregister returns).
  if (oldUi) {
    if (oldListener) {
      oldUi->removeEventListener(oldListener);
    }
    if (oldMount) {
      oldUi->unregisterMountHook(*oldMount);
    }
    if (oldCommit) {
      oldUi->unregisterCommitHook(*oldCommit);
    }
  }
}

std::shared_ptr<UIManager> lockUiManager() {
  std::lock_guard<std::mutex> lock(gRuntimeMutex);
  auto ui = gUiManager.lock();
  if (!ui) {
    gHasUiManager.store(false, std::memory_order_release);
  }
  return ui;
}

void triggerSurfaceCommit(const std::shared_ptr<UIManager>& uiManager, SurfaceId surfaceId) {
  if (!uiManager) {
    return;
  }
  const auto commitOne = [](const ShadowTree& shadowTree) {
    shadowTree.commit(
        [](const RootShadowNode& oldRootShadowNode) -> RootShadowNode::Unshared {
          return std::static_pointer_cast<RootShadowNode>(
              static_cast<const ShadowNode&>(oldRootShadowNode).clone(ShadowNodeFragment{}));
        },
        ShadowTree::CommitOptions{
            /*enableStateReconciliation=*/false,
            /*mountSynchronously=*/true,
        });
  };

  if (surfaceId >= 0) {
    uiManager->getShadowTreeRegistry().visit(surfaceId, commitOne);
  } else {
    uiManager->getShadowTreeRegistry().enumerate(
        [&](const ShadowTree& shadowTree, bool& /*stop*/) { commitOne(shadowTree); });
  }
}

} // namespace

bool NucRnRuntime::installHooks(
    std::shared_ptr<UIManager> uiManager,
    bool installFabricEventListener) {
  if (!uiManager) {
    return false;
  }

  {
    std::lock_guard<std::mutex> lifecycleLock(gLifecycleMutex);

    // If already attached to the exact same UIManager instance, keep existing hooks.
    {
      std::lock_guard<std::mutex> lock(gRuntimeMutex);
      auto current = gUiManager.lock();
      if (current && current.get() == uiManager.get() && gCommitHook && gMountHook) {
        return true;
      }
    }

    // Cleanly detach any prior UIManager outside gRuntimeMutex.
    uninstallHooksUnderLifecycleLock();
    NucRnRegistry::instance().resetForNewSession();

    auto newCommitHook = std::make_unique<NucRnCommitHook>();
    auto newMountHook = std::make_unique<NucRnMountHook>();
    std::shared_ptr<const EventListener> newListener;
    if (installFabricEventListener) {
      newListener = createNucRnEventListener();
    }

    // Register strictly OUTSIDE gRuntimeMutex (Req #4: prevents AB-BA with RN internal locks).
    uiManager->registerCommitHook(*newCommitHook);
    uiManager->registerMountHook(*newMountHook);
    if (newListener) {
      uiManager->addEventListener(newListener);
    }

    {
      std::lock_guard<std::mutex> lock(gRuntimeMutex);
      gUiManager = uiManager;
      gCommitHook = std::move(newCommitHook);
      gMountHook = std::move(newMountHook);
      gEventListener = std::move(newListener);
      gHasUiManager.store(true, std::memory_order_release);
    }
  }

  notifyWatchedStates(NucRnRegistry::instance().sheetWatchedStates());

  if (installFabricEventListener) {
    logLine("[nucss-rn] Fabric hooks + passive EventListener installed");
  } else {
    logLine("[nucss-rn] Fabric hooks installed");
  }
  return true;
}

void NucRnRuntime::installJsi(
    facebook::jsi::Runtime& runtime,
    bool installFabricEventListener,
    std::shared_ptr<facebook::react::CallInvoker> callInvoker) {
  /* === rn-js-api === */
  if (callInvoker) {
    NucRnValues::instance().attachCallInvoker(callInvoker);
    NucRnMotion::instance().attachCallInvoker(std::move(callInvoker));
  }
  /* === /rn-js-api === */
  installNucRnJsiObject(runtime, installFabricEventListener);
}

bool NucRnRuntime::install(
    facebook::jsi::Runtime& runtime,
    std::shared_ptr<UIManager> uiManager,
    bool installFabricEventListener,
    std::shared_ptr<facebook::react::CallInvoker> callInvoker) {
  if (uiManager) {
    installHooks(std::move(uiManager), installFabricEventListener);
  }
  installJsi(runtime, installFabricEventListener, std::move(callInvoker));
  return true;
}

bool NucRnRuntime::ensureUiManagerAttached(
    std::shared_ptr<UIManager> uiManager,
    bool installFabricEventListener) {
  if (!uiManager) {
    return false;
  }
  return installHooks(std::move(uiManager), installFabricEventListener);
}

bool NucRnRuntime::hasUiManager() noexcept {
  return gHasUiManager.load(std::memory_order_acquire);
}

void NucRnRuntime::uninstall() {
  NucRnMotion::instance().detach();
  NucRnValues::instance().detach();
  {
    std::lock_guard<std::mutex> lifecycleLock(gLifecycleMutex);
    uninstallHooksUnderLifecycleLock();
#ifdef __ANDROID__
    auto& reg = NucRnRegistry::instance();
    std::lock_guard lock(reg.mutex());
    ++reg.mountBinding;
    for (auto& surface : reg.surfaces_) revokeAndroidMountPairs(surface.second.mountPairs);
#endif
  }
  notifyWatchedStates(0);
}

bool NucRnRuntime::registerStyles(const uint8_t* bytes, size_t len, FontAliases aliases) {
  std::string err;
  const bool ok = NucRnRegistry::instance().setStylesheet(bytes, len, &err, std::move(aliases));
  if (ok) {
    notifyWatchedStates(NucRnRegistry::instance().sheetWatchedStates());
    logLine("[nucss-rn] stylesheet registered (" + std::to_string(len) + " bytes)");
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
    /* === rn-js-api === */
    NucRnValues::instance().notifyRootChanged();
    /* === /rn-js-api === */
  } else {
    logLine("[nucss-rn] stylesheet registration failed: " + err);
  }
  return ok;
}

void NucRnRuntime::setRootAttr(
    const std::string& key,
    const std::optional<std::string>& value) {
  if (NucRnRegistry::instance().setRootAttr(key, value)) {
    logLine(
        "[nucss-rn] setRootAttr " + key + "=" + (value.has_value() ? *value : std::string("<removed>")));
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
    /* === rn-js-api === */
    NucRnValues::instance().notifyRootChanged();
    /* === /rn-js-api === */
  }
}

void NucRnRuntime::setEnvironment(
    float width,
    float height,
    float scale,
    float fontScale,
    bool dark) {
  if (NucRnRegistry::instance().setEnvironment(width, height, scale, fontScale, dark)) {
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
    /* === rn-js-api === */
    NucRnValues::instance().notifyRootChanged();
    /* === /rn-js-api === */
  }
}

void NucRnRuntime::setSafeAreaInsets(float top, float right, float bottom, float left) {
  if (NucRnRegistry::instance().setSafeAreaInsets(top, right, bottom, left)) {
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
    /* === rn-js-api === */
    NucRnValues::instance().notifyRootChanged();
    /* === /rn-js-api === */
  }
}

void NucRnRuntime::setActiveTags(SurfaceId surfaceId, const std::vector<Tag>& activeTags) {
  bool shouldCommit = false;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    shouldCommit = reg.setActiveTagsLocked(surfaceId, activeTags);
  }
  if (shouldCommit) {
    triggerSurfaceCommit(lockUiManager(), surfaceId);
    /* === rn-js-api === */
    NucRnValues::instance().notifyTreeChanged();
    /* === /rn-js-api === */
  }
}

void NucRnRuntime::clearActiveSurface(SurfaceId surfaceId) {
  bool shouldCommit = false;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    shouldCommit = reg.clearActiveSurfaceLocked(surfaceId);
  }
  if (shouldCommit) {
    triggerSurfaceCommit(lockUiManager(), surfaceId);
    /* === rn-js-api === */
    NucRnValues::instance().notifyTreeChanged();
    /* === /rn-js-api === */
  }
}

void NucRnRuntime::setFocusedNode(SurfaceId surfaceId, Tag oldTag, Tag newTag) {
  bool shouldCommit = false;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    shouldCommit = reg.setFocusedNodeLocked(surfaceId, oldTag, newTag);
  }
  if (shouldCommit) {
    triggerSurfaceCommit(lockUiManager(), surfaceId);
    /* === rn-js-api === */
    NucRnValues::instance().notifyTreeChanged();
    /* === /rn-js-api === */
  }
}

/* === rn-targets-states === */
bool NucRnRuntime::registerTarget(
    const std::string& componentName,
    uint32_t componentKind,
    uint32_t flags,
    const std::string& mappingsEncoded) {
  uint32_t sanitizedKind = NUC_RN_KIND_VIEW;
  if (!NucRnTargetRegistry::instance().registerCustomTarget(
          componentName, componentKind, flags, mappingsEncoded, &sanitizedKind)) {
    return false;
  }
  bool shouldCommit = false;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    shouldCommit = reg.reclassifyComponentLocked(componentName, sanitizedKind);
  }
  if (shouldCommit) {
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
  }
  return true;
}

void NucRnRuntime::setHoverTags(SurfaceId surfaceId, const std::vector<Tag>& hoverTags) {
  bool shouldCommit = false;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    shouldCommit = reg.setHoverTagsLocked(surfaceId, hoverTags);
  }
  if (shouldCommit) {
    triggerSurfaceCommit(lockUiManager(), surfaceId);
  }
}

void NucRnRuntime::clearHoverSurface(SurfaceId surfaceId) {
  bool shouldCommit = false;
  {
    auto& reg = NucRnRegistry::instance();
    std::lock_guard<std::mutex> lock(reg.mutex());
    shouldCommit = reg.clearHoverSurfaceLocked(surfaceId);
  }
  if (shouldCommit) {
    triggerSurfaceCommit(lockUiManager(), surfaceId);
  }
}
/* === /rn-targets-states === */

void NucRnRuntime::commitSurface(SurfaceId surfaceId) {
  triggerSurfaceCommit(lockUiManager(), surfaceId);
}

void NucRnRuntime::setPlatformDispatchMain(PlatformDispatchMainFn fn) {
  std::lock_guard<std::mutex> lock(gPlatformMutex);
  gDispatchMain = std::move(fn);
}

void NucRnRuntime::setPlatformNativeIdInspector(PlatformNativeIdInspector fn, uint64_t ownerId) {
  std::lock_guard<std::mutex> lock(gPlatformMutex);
  gNativeIdInspector = std::move(fn);
  gNativeIdInspectorOwner = ownerId;
}

void NucRnRuntime::setPlatformSvgInvalidator(PlatformSvgInvalidator fn) {
  std::lock_guard<std::mutex> lock(gPlatformMutex);
  gSvgInvalidator = std::move(fn);
}

void NucRnRuntime::setPlatformLogger(PlatformLogFn fn) {
  std::lock_guard<std::mutex> lock(gPlatformMutex);
  gLogger = std::move(fn);
}

void NucRnRuntime::setPlatformWatchedStatesListener(
    PlatformWatchedStatesFn fn,
    uint64_t ownerId) {
  {
    std::lock_guard<std::mutex> lock(gPlatformMutex);
    gWatchedStatesListener = std::move(fn);
    gWatchedStatesListenerOwner = ownerId;
  }
  notifyWatchedStates(NucRnRegistry::instance().sheetWatchedStates());
}

void NucRnRuntime::setPlatformMotionScheduler(PlatformMotionSchedulerFn fn, uint64_t ownerId) {
  NucRnMotion::instance().setPlatformScheduler(std::move(fn), ownerId);
}

void NucRnRuntime::setPlatformVisualBatchApplier(
    PlatformVisualBatchApplierFn fn,
    uint64_t ownerId) {
  NucRnMotion::instance().setPlatformVisualApplier(std::move(fn), ownerId);
}

void NucRnRuntime::clearPlatformHooksIfOwner(uint64_t ownerId) {
  if (ownerId == 0) {
    return;
  }
  PlatformNativeIdInspector oldInspector;
  PlatformWatchedStatesFn oldWatched;
  {
    std::lock_guard<std::mutex> lock(gPlatformMutex);
    if (gNativeIdInspectorOwner == ownerId) {
      oldInspector = std::move(gNativeIdInspector);
      gNativeIdInspectorOwner = 0;
    }
    if (gWatchedStatesListenerOwner == ownerId) {
      oldWatched = std::move(gWatchedStatesListener);
      gWatchedStatesListenerOwner = 0;
    }
  }
  oldInspector = nullptr;
  oldWatched = nullptr;
  NucRnMotion::instance().clearPlatformHooksIfOwner(ownerId);
}

void NucRnRuntime::dispatchMain(void (*fn)()) {
  if (fn == nullptr) {
    return;
  }
  PlatformDispatchMainFn dispatcher;
  {
    std::lock_guard<std::mutex> lock(gPlatformMutex);
    dispatcher = gDispatchMain;
  }
  if (dispatcher) {
    dispatcher(fn);
  } else {
    fn();
  }
}

void NucRnRuntime::invokePlatformSvgInvalidator(SurfaceId surfaceId, Tag tag) {
  PlatformSvgInvalidator fn;
  {
    std::lock_guard<std::mutex> lock(gPlatformMutex);
    fn = gSvgInvalidator;
  }
  if (fn) {
    fn(surfaceId, tag);
  }
}

NodeInspection NucRnRuntime::inspectNode(Tag tag, std::optional<SurfaceId> surfaceId) {
  PlatformNativeIdInspector inspector;
  {
    std::lock_guard<std::mutex> lock(gPlatformMutex);
    inspector = gNativeIdInspector;
  }
  NodeInspection info = NucRnRegistry::instance().inspectNode(tag, surfaceId, inspector);
#ifdef NUC_RN_FULL
  if (info.cssView.has_value()) {
    // Read-only walk of the newest committed revision, outside every nucss lock.
    bool foundInTree = false;
    if (auto uiManager = lockUiManager()) {
      uiManager->getShadowTreeRegistry().visit(info.surfaceId, [&](const ShadowTree& shadowTree) {
        const auto root = shadowTree.getCurrentRevision().rootShadowNode;
        if (!root) {
          return;
        }
        std::vector<const ShadowNode*> stack{root.get()};
        while (!stack.empty()) {
          const ShadowNode* node = stack.back();
          stack.pop_back();
          if (node->getTag() == tag) {
            if (const auto* cssNode = dynamic_cast<const CssViewShadowNode*>(node)) {
              const CssViewState& st = cssNode->stateDataOrDefault();
              info.cssView->hasState = cssNode->getState() != nullptr;
              info.cssView->yogaPassthrough = st.yogaPassthrough;
              info.cssView->nativePaint = st.nativePaint;
              info.cssView->islandRoot = st.isIslandRoot;
              info.cssView->formsView =
                  cssNode->getTraits().check(ShadowNodeTraits::Trait::FormsView);
              foundInTree = true;
            }
            return;
          }
          for (const auto& child : node->getChildren()) {
            stack.push_back(child.get());
          }
        }
      });
    }
    if (!foundInTree) {
      info.cssView.reset();
    }
  }
#endif
  return info;
}

void NucRnRuntime::logLine(const std::string& message) {
  PlatformLogFn fn;
  {
    std::lock_guard<std::mutex> lock(gPlatformMutex);
    fn = gLogger;
  }
  if (fn) {
    fn(message);
    return;
  }
#ifdef __ANDROID__
  __android_log_print(ANDROID_LOG_INFO, "NucssRnLite", "%s", message.c_str());
#else
  std::fprintf(stderr, "%s\n", message.c_str());
#endif
}

/* === rn-js-api === */
void NucRnRuntime::setCallInvoker(std::shared_ptr<facebook::react::CallInvoker> callInvoker) {
  NucRnValues::instance().attachCallInvoker(callInvoker);
  NucRnMotion::instance().attachCallInvoker(std::move(callInvoker));
}

void NucRnRuntime::setRootClasses(const std::string& classes) {
  if (NucRnRegistry::instance().setRootClasses(classes)) {
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
    NucRnValues::instance().notifyRootChanged();
  }
}

bool NucRnRuntime::setRootVar(
    const std::string& name,
    const std::optional<std::string>& value) {
  const auto res = NucRnRegistry::instance().setRootVar(name, value);
  if (res.changed) {
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
    NucRnValues::instance().notifyRootChanged();
  }
  return res.accepted;
}

bool NucRnRuntime::setColorRoles(bool dark, const uint32_t* argbRoles, size_t count) {
  const auto [accepted, shouldCommit] =
      NucRnRegistry::instance().setColorRoles(dark, argbRoles, count);
  if (shouldCommit) {
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
    NucRnValues::instance().notifyRootChanged();
  }
  return accepted;
}

void NucRnRuntime::setAccessibility(
    std::optional<bool> reducedMotion,
    std::optional<bool> highContrast) {
  if (NucRnRegistry::instance().setAccessibility(reducedMotion, highContrast)) {
    triggerSurfaceCommit(lockUiManager(), NUC_RN_ALL_SURFACES);
    NucRnValues::instance().notifyRootChanged();
  }
}

bool NucRnRuntime::isDark() noexcept {
  return NucRnRegistry::instance().isDark();
}
/* === /rn-js-api === */

} // namespace nucss::rnlite
