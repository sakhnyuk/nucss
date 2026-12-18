#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <ReactCommon/CallInvoker.h>
#include <jsi/jsi.h>
#include <react/renderer/core/ReactPrimitives.h>
#include <react/renderer/uimanager/UIManager.h>

#include "NucRnMotion.h"
#include "NucRnRegistry.h"

namespace nucss::rnlite {

using PlatformDispatchMainFn = std::function<void(void (*)())>;
using PlatformSvgInvalidator =
    std::function<void(facebook::react::SurfaceId, facebook::react::Tag)>;
using PlatformLogFn = std::function<void(const std::string&)>;
using PlatformWatchedStatesFn = std::function<void(uint32_t)>;

class NucRnRuntime {
 public:
  // Installs UIManager hooks (commit + mount + optional iOS passive EventListener)
  // and binds global.__nucRn onto the JSI runtime.
  static bool install(
      facebook::jsi::Runtime& runtime,
      std::shared_ptr<facebook::react::UIManager> uiManager,
      bool installFabricEventListener = true,
      std::shared_ptr<facebook::react::CallInvoker> callInvoker = nullptr);

  // Installs only UIManager hooks (used by Android getBindingsInstaller before JS runs).
  static bool installHooks(
      std::shared_ptr<facebook::react::UIManager> uiManager,
      bool installFabricEventListener = true);

  // Installs only global.__nucRn JSI HostObject.
  static void installJsi(
      facebook::jsi::Runtime& runtime,
      bool installFabricEventListener = true,
      std::shared_ptr<facebook::react::CallInvoker> callInvoker = nullptr);

  // Lazy UIManager attachment if UIManagerBinding wasn't ready during initial install.
  static bool ensureUiManagerAttached(
      std::shared_ptr<facebook::react::UIManager> uiManager,
      bool installFabricEventListener = true);
  static bool hasUiManager() noexcept;

  // Clean deadlock-free teardown (unregisters hooks strictly outside runtimeMutex_).
  static void uninstall();

  // Stylesheet, root attrs, environment (all trigger ShadowTree::commit outside locks).
  static bool registerStyles(const uint8_t* bytes, size_t len, FontAliases aliases = {});
  static void setRootAttr(const std::string& key, const std::optional<std::string>& value);
  static void setEnvironment(float width, float height, float scale, float fontScale, bool dark);
  static void setSafeAreaInsets(float top, float right, float bottom, float left);

  // Interactive states (trigger at most 1 ShadowTree::commit per surface outside locks).
  static void setActiveTags(
      facebook::react::SurfaceId surfaceId,
      const std::vector<facebook::react::Tag>& activeTags);
  static void clearActiveSurface(facebook::react::SurfaceId surfaceId);
  static void setFocusedNode(
      facebook::react::SurfaceId surfaceId,
      facebook::react::Tag oldTag,
      facebook::react::Tag newTag);

  /* === rn-targets-states === */
  static bool registerTarget(
      const std::string& componentName,
      uint32_t componentKind,
      uint32_t flags,
      const std::string& mappingsEncoded);
  static void setHoverTags(
      facebook::react::SurfaceId surfaceId,
      const std::vector<facebook::react::Tag>& hoverTags);
  static void clearHoverSurface(facebook::react::SurfaceId surfaceId);
  /* === /rn-targets-states === */

  // Commit a single surface (or NUC_RN_ALL_SURFACES) outside all locks.
  static void commitSurface(facebook::react::SurfaceId surfaceId);

  // Platform hook registration.
  static void setPlatformDispatchMain(PlatformDispatchMainFn fn);
  static void setPlatformNativeIdInspector(PlatformNativeIdInspector fn, uint64_t ownerId = 0);
  static void setPlatformSvgInvalidator(PlatformSvgInvalidator fn);
  static void setPlatformLogger(PlatformLogFn fn);
  static void setPlatformWatchedStatesListener(PlatformWatchedStatesFn fn, uint64_t ownerId = 0);
  static void setPlatformMotionScheduler(PlatformMotionSchedulerFn fn, uint64_t ownerId = 0);
  static void setPlatformVisualBatchApplier(PlatformVisualBatchApplierFn fn, uint64_t ownerId = 0);
  static void clearPlatformHooksIfOwner(uint64_t ownerId);

  static void dispatchMain(void (*fn)());
  static void invokePlatformSvgInvalidator(
      facebook::react::SurfaceId surfaceId,
      facebook::react::Tag tag);
  static NodeInspection inspectNode(
      facebook::react::Tag tag,
      std::optional<facebook::react::SurfaceId> surfaceId = std::nullopt);
  static void logLine(const std::string& message);

  /* === rn-js-api === */
  static void setCallInvoker(std::shared_ptr<facebook::react::CallInvoker> callInvoker);
  static void setRootClasses(const std::string& classes);
  static bool setRootVar(const std::string& name, const std::optional<std::string>& value);
  static bool setColorRoles(bool dark, const uint32_t* argbRoles, size_t count);
  static void setAccessibility(
      std::optional<bool> reducedMotion,
      std::optional<bool> highContrast);
  static bool isDark() noexcept;
  /* === /rn-js-api === */
};

} // namespace nucss::rnlite
