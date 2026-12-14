#pragma once

#include <atomic>
#include <memory>

#include <ReactCommon/BindingsInstallerHolder.h>
/* === rn-js-api === */
#include <ReactCommon/CallInvokerHolder.h>
/* === /rn-js-api === */
#include <fbjni/fbjni.h>
#include <react/fabric/JFabricUIManager.h>
#include <react/renderer/uimanager/UIManager.h>

namespace nucss::rnlite::android {

struct AndroidRuntimeState {
  std::atomic<bool> jsiInstalled{false};
  std::atomic<bool> destroyed{false};
  std::weak_ptr<facebook::react::UIManager> uiManager;
};

class NucRnAndroidRuntime : public facebook::jni::HybridClass<NucRnAndroidRuntime> {
 public:
  static constexpr auto kJavaDescriptor = "Lcom/nucss/rnlite/NucRnNativeRuntime;";

  static facebook::jni::local_ref<jhybriddata> initHybrid(
      facebook::jni::alias_ref<jhybridobject> jThis);

  static void registerNatives();

  ~NucRnAndroidRuntime() override;

 private:
  friend HybridBase;
  explicit NucRnAndroidRuntime(facebook::jni::alias_ref<jhybridobject> jThis);

  void configurePlatformCallbacks();

  facebook::jni::local_ref<facebook::react::BindingsInstallerHolder::javaobject>
  getBindingsInstallerCxx(
      facebook::jni::alias_ref<facebook::react::JFabricUIManager::javaobject> fabricUIManager);

  jboolean nativeInstallWithRuntime(
      facebook::jni::alias_ref<facebook::react::JFabricUIManager::javaobject> fabricUIManager,
      jlong jsContextPtr);

  jboolean nativeHasPendingPreallocPatches();
  void nativeDrainPreallocPatches();
  jlong nativeClaimPrealloc(jint surfaceId, jint tag, jlong generation, jlong ticket);

  void nativeSetActiveTags(jint surfaceId, facebook::jni::alias_ref<facebook::jni::JArrayInt> tags);
  void nativeClearActiveSurface(jint surfaceId);
  void nativeSetFocusedNode(jint surfaceId, jint oldTag, jint newTag);
  /* === rn-targets-states === */
  void nativeSetHoverTags(jint surfaceId, facebook::jni::alias_ref<facebook::jni::JArrayInt> tags);
  void nativeClearHoverSurface(jint surfaceId);
  /* === /rn-targets-states === */
  void nativeUninstall();

  /* === rn-js-api === */
  void nativeSetCallInvoker(
      facebook::jni::alias_ref<facebook::react::CallInvokerHolder::javaobject> callInvokerHolder);
  void nativeSetColorRoles(
      jboolean dark,
      facebook::jni::alias_ref<facebook::jni::JArrayInt> roles);
  void nativeSetSafeAreaInsets(jfloat top, jfloat right, jfloat bottom, jfloat left);
  /* === /rn-js-api === */
  void nativeOnMotionFrame();

  // Weak Java ref prevents leaking ReactApplicationContext / Activity (Req #4).
  facebook::jni::weak_ref<jhybridobject> weakJavaPart_;
  std::shared_ptr<AndroidRuntimeState> state_;
  uint64_t ownerId_{0};
};

} // namespace nucss::rnlite::android
