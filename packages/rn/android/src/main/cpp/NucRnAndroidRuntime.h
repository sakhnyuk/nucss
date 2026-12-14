#pragma once

#include <atomic>
#include <cstdint>
#include <memory>
#include <mutex>

#include <ReactCommon/BindingsInstallerHolder.h>
#include <ReactCommon/CallInvokerHolder.h>
#include <fbjni/fbjni.h>
#if __has_include(<react/fabric/JFabricUIManager.h>)
#include <react/fabric/JFabricUIManager.h>
#else
#include <React/fabric/JFabricUIManager.h>
#endif
#include <react/renderer/uimanager/UIManager.h>

namespace nucss::rn::android {

void ensureCssViewComponentDescriptorRegistered();
void ensureAndroidDispatchMainRegistered();

struct AndroidRuntimeState {
  std::atomic<bool> jsiInstalled{false};
  std::atomic<bool> destroyed{false};
  std::weak_ptr<facebook::react::UIManager> uiManager;
  // Leaf mutex guarding JNI motion-schedule deduplication (never held across JNI calls).
  std::mutex motionScheduleMutex;
  uint8_t lastMotionMode{0};
  uint64_t lastMotionSeq{0};
};

class NucRnAndroidRuntime : public facebook::jni::HybridClass<NucRnAndroidRuntime> {
 public:
  static constexpr auto kJavaDescriptor = "Lcom/nucss/rn/NucRnNativeRuntime;";

  static facebook::jni::local_ref<jhybriddata> initHybrid(
      facebook::jni::alias_ref<jhybridobject> jThis);

  static void registerNatives();

  // Stateless main-Looper callback runner (never gated on runtime instance lifetime so follow-up
  // commit guards such as `gFollowUpScheduled` always reset even across reload/teardown).
  static void nativeRunMainCallback(facebook::jni::alias_ref<jclass>, jlong fnPtr);

  // Zero-copy pull of CssViewState (`motionBytes` strictly before `paintBytes`) from Fabric's
  // `StateWrapperImpl` on the Android UI thread. Returns `CssViewState::initialized`.
  static jboolean nativeSyncCssViewState(
      facebook::jni::alias_ref<jclass>,
      facebook::jni::alias_ref<jobject> stateWrapperObj,
      facebook::jni::alias_ref<jobject> cssViewObj,
      jint surfaceId,
      jint tag,
      jboolean hasCssPaint,
      jlong lastPaintRev,
      jlong lastMotionRev);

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
  void nativeSetHoverTags(jint surfaceId, facebook::jni::alias_ref<facebook::jni::JArrayInt> tags);
  void nativeClearHoverSurface(jint surfaceId);
  void nativeUninstall();

  void nativeSetCallInvoker(
      facebook::jni::alias_ref<facebook::react::CallInvokerHolder::javaobject> callInvokerHolder);
  void nativeSetColorRoles(
      jboolean dark,
      facebook::jni::alias_ref<facebook::jni::JArrayInt> roles);
  void nativeSetSafeAreaInsets(jfloat top, jfloat right, jfloat bottom, jfloat left);
  void nativeOnMotionFrame();

  // Weak Java ref prevents leaking ReactApplicationContext / Activity.
  facebook::jni::weak_ref<jhybridobject> weakJavaPart_;
  std::shared_ptr<AndroidRuntimeState> state_;
  uint64_t ownerId_{0};
};

} // namespace nucss::rn::android
