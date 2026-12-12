#include "NucRnAndroidRuntime.h"

#include <algorithm>
#include <array>
#include <cstdint>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <fbjni/ByteBuffer.h>
#include <jsi/jsi.h>
#if __has_include(<react/fabric/CoreComponentsRegistry.h>)
#include <react/fabric/CoreComponentsRegistry.h>
#else
#include <React/fabric/CoreComponentsRegistry.h>
#endif
#if __has_include(<react/fabric/FabricUIManagerBinding.h>)
#include <react/fabric/FabricUIManagerBinding.h>
#else
#include <React/fabric/FabricUIManagerBinding.h>
#endif
#if __has_include(<react/fabric/StateWrapperImpl.h>)
#include <react/fabric/StateWrapperImpl.h>
#else
#include <React/fabric/StateWrapperImpl.h>
#endif
#include <react/jni/ReadableNativeMap.h>
#include <react/renderer/componentregistry/ComponentDescriptorProvider.h>
#include <react/renderer/scheduler/Scheduler.h>

#include "CssViewComponentDescriptor.h"
#include "CssViewShadowNode.h"
#include "CssViewState.h"
#include "NucRnMotion.h"
#include "NucRnPropsFastPath.h"
#include "NucRnRegistry.h"
#include "NucRnRuntime.h"

namespace nucss::rn::android {

namespace {

using namespace facebook;
using namespace facebook::jni;
using namespace facebook::react;
using nucss::rnlite::NucRnMotion;
using nucss::rnlite::NucRnRegistry;
using nucss::rnlite::NucRnRuntime;
using nucss::rnlite::PendingPreallocPatch;
using nucss::rnlite::VisualFrameUpdate;
using nucss::rnlite::buildMotionVisualDynamic;

std::shared_ptr<UIManager> extractUiManager(
    alias_ref<JFabricUIManager::javaobject> fabricUIManager) {
  if (!fabricUIManager) {
    NucRnRuntime::logLine("[nucss-rn] android: fabricUIManager is null");
    return nullptr;
  }
  auto* binding = fabricUIManager->getBinding();
  if (binding == nullptr) {
    NucRnRuntime::logLine("[nucss-rn] android: FabricUIManagerBinding is null");
    return nullptr;
  }
  auto scheduler = binding->getScheduler();
  if (!scheduler) {
    NucRnRuntime::logLine("[nucss-rn] android: Scheduler is null");
    return nullptr;
  }
  return scheduler->getUIManager();
}

std::atomic<uint64_t> gNextAndroidRuntimeOwnerId{1};

} // namespace

void ensureCssViewComponentDescriptorRegistered() {
  auto providerRegistry = CoreComponentsRegistry::sharedProviderRegistry();
  if (providerRegistry) {
    providerRegistry->add(concreteComponentDescriptorProvider<CssViewComponentDescriptor>());
  }
}

void ensureAndroidDispatchMainRegistered() {
  static std::once_flag once;
  std::call_once(once, [] {
    // Process-wide async main-Looper dispatch matching iOS `dispatch_async(main_queue, fn)`.
    // Never gated on a specific `NucRnAndroidRuntime` instance so pending follow-up commits
    // (`@container` resize & nested island convergence) always execute and clear `gFollowUpScheduled`
    // even across JS reload / instance teardown.
    NucRnRuntime::setPlatformDispatchMain([](void (*fn)()) {
      if (fn == nullptr) {
        return;
      }
      ThreadScope::WithClassLoader([&]() {
        auto cls = NucRnAndroidRuntime::javaClassStatic();
        static const auto method =
            cls->getStaticMethod<void(jlong)>("dispatchMainFromNative");
        method(cls, static_cast<jlong>(reinterpret_cast<uintptr_t>(fn)));
      });
    });
  });
}

NucRnAndroidRuntime::NucRnAndroidRuntime(alias_ref<jhybridobject> jThis)
    : weakJavaPart_(make_weak(jThis)),
      state_(std::make_shared<AndroidRuntimeState>()),
      ownerId_(gNextAndroidRuntimeOwnerId.fetch_add(1, std::memory_order_relaxed)) {
  ensureCssViewComponentDescriptorRegistered();
  ensureAndroidDispatchMainRegistered();
}

NucRnAndroidRuntime::~NucRnAndroidRuntime() {
  state_->destroyed.store(true, std::memory_order_release);
  NucRnRuntime::clearPlatformHooksIfOwner(ownerId_);
}

local_ref<NucRnAndroidRuntime::jhybriddata> NucRnAndroidRuntime::initHybrid(
    alias_ref<jhybridobject> jThis) {
  return makeCxxInstance(jThis);
}

void NucRnAndroidRuntime::registerNatives() {
  registerHybrid({
      makeNativeMethod("initHybrid", NucRnAndroidRuntime::initHybrid),
      makeNativeMethod(
          "getBindingsInstallerCxx", NucRnAndroidRuntime::getBindingsInstallerCxx),
      makeNativeMethod(
          "nativeInstallWithRuntime", NucRnAndroidRuntime::nativeInstallWithRuntime),
      makeNativeMethod(
          "nativeHasPendingPreallocPatches",
          NucRnAndroidRuntime::nativeHasPendingPreallocPatches),
      makeNativeMethod(
          "nativeDrainPreallocPatches", NucRnAndroidRuntime::nativeDrainPreallocPatches),
      makeNativeMethod("nativeSetActiveTags", NucRnAndroidRuntime::nativeSetActiveTags),
      makeNativeMethod(
          "nativeClearActiveSurface", NucRnAndroidRuntime::nativeClearActiveSurface),
      makeNativeMethod("nativeSetFocusedNode", NucRnAndroidRuntime::nativeSetFocusedNode),
      makeNativeMethod("nativeSetHoverTags", NucRnAndroidRuntime::nativeSetHoverTags),
      makeNativeMethod(
          "nativeClearHoverSurface", NucRnAndroidRuntime::nativeClearHoverSurface),
      makeNativeMethod("nativeUninstall", NucRnAndroidRuntime::nativeUninstall),
      makeNativeMethod("nativeSetCallInvoker", NucRnAndroidRuntime::nativeSetCallInvoker),
      makeNativeMethod("nativeSetColorRoles", NucRnAndroidRuntime::nativeSetColorRoles),
      makeNativeMethod("nativeSetSafeAreaInsets", NucRnAndroidRuntime::nativeSetSafeAreaInsets),
      makeNativeMethod("nativeOnMotionFrame", NucRnAndroidRuntime::nativeOnMotionFrame),
      makeNativeMethod("nativeRunMainCallback", NucRnAndroidRuntime::nativeRunMainCallback),
      makeNativeMethod("nativeSyncCssViewState", NucRnAndroidRuntime::nativeSyncCssViewState),
  });
}

void NucRnAndroidRuntime::nativeSyncCssViewState(
    alias_ref<jclass>,
    alias_ref<jobject> stateWrapperObj,
    alias_ref<jobject> cssViewObj,
    jlong lastPaintRev,
    jlong lastMotionRev) {
  if (!stateWrapperObj || !cssViewObj) {
    return;
  }
  if (!stateWrapperObj->isInstanceOf(StateWrapperImpl::javaClassStatic())) {
    return;
  }
  auto wrapperRef = static_ref_cast<StateWrapperImpl::javaobject>(stateWrapperObj);
  auto* cxxWrapper = wrapperRef->cthis();
  if (cxxWrapper == nullptr) {
    return;
  }
  auto state = cxxWrapper->getState();
  if (!state) {
    return;
  }
  const auto* concrete = dynamic_cast<const CssViewShadowNode::ConcreteState*>(state.get());
  if (concrete == nullptr) {
    return;
  }

  const CssViewState& data = concrete->getData();
  const uint64_t prevPaint = (lastPaintRev > 0) ? static_cast<uint64_t>(lastPaintRev) : 0ULL;
  const uint64_t prevMotion = (lastMotionRev > 0) ? static_cast<uint64_t>(lastMotionRev) : 0ULL;

  // Zero-allocation fast exit when neither motion nor paint revision advanced.
  if (data.motionRev <= prevMotion && data.paintRev <= prevPaint) {
    return;
  }

  static const auto cssViewClass = findClassStatic("com/nucss/rn/CssViewGroup");
  static const auto onMotionMethod =
      cssViewClass->getMethod<void(jlong, alias_ref<JByteBuffer>)>("onNativeMotionState");
  static const auto onPaintMethod =
      cssViewClass->getMethod<void(jlong, alias_ref<JByteBuffer>)>("onNativePaintState");

  auto wrapBuffer = [](const SharedByteBuffer& buf) -> local_ref<JByteBuffer> {
    if (!buf || buf->empty()) {
      return nullptr;
    }
    return JByteBuffer::wrapBytes(const_cast<uint8_t*>(buf->data()), buf->size());
  };

  // Order is critical: deliver `motion` strictly BEFORE `paint` so `ViewMotion` captures
  // on-screen values before the paint batch mutates model drawables/properties.
  // `state` stays pinned on the stack for the entire synchronous JNI call so direct buffers
  // never dangle.
  if (data.motionRev > prevMotion) {
    auto motionBuf = wrapBuffer(data.motionBytes);
    onMotionMethod(cssViewObj, static_cast<jlong>(data.motionRev), motionBuf);
  }
  if (data.paintRev > prevPaint) {
    auto paintBuf = wrapBuffer(data.paintBytes);
    onPaintMethod(cssViewObj, static_cast<jlong>(data.paintRev), paintBuf);
  }
}

void NucRnAndroidRuntime::configurePlatformCallbacks() {
  ensureCssViewComponentDescriptorRegistered();
  ensureAndroidDispatchMainRegistered();

  auto localJava = weakJavaPart_.lockLocal();
  if (!localJava) {
    return;
  }

  auto weakState = std::weak_ptr<AndroidRuntimeState>(state_);
  auto weakJava = make_weak(localJava);

  auto weakStateForWatched = std::weak_ptr<AndroidRuntimeState>(state_);
  auto weakJavaForWatched = make_weak(localJava);

  auto weakStateForSched = std::weak_ptr<AndroidRuntimeState>(state_);
  auto weakJavaForSched = make_weak(localJava);

  auto weakStateForVisual = std::weak_ptr<AndroidRuntimeState>(state_);
  auto weakJavaForVisual = make_weak(localJava);

  NucRnRuntime::setPlatformNativeIdInspector(
      [weakJava = std::move(weakJava), weakState = std::move(weakState)](
          SurfaceId surfaceId, Tag tag) -> std::optional<std::string> {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return std::nullopt;
        }
        std::optional<std::string> out;
        ThreadScope::WithClassLoader([&]() {
          auto javaObj = weakJava.lockLocal();
          if (!javaObj) {
            return;
          }
          static const auto method =
              NucRnAndroidRuntime::javaClassLocal()
                  ->getMethod<local_ref<JString>(jint, jint)>("inspectNativeId");
          auto result = method(javaObj, static_cast<jint>(surfaceId), static_cast<jint>(tag));
          if (result) {
            out = result->toStdString();
          }
        });
        return out;
      },
      ownerId_);

  NucRnRuntime::setPlatformWatchedStatesListener(
      [weakJava = std::move(weakJavaForWatched), weakState = std::move(weakStateForWatched)](
          uint32_t mask) {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return;
        }
        ThreadScope::WithClassLoader([&]() {
          auto javaObj = weakJava.lockLocal();
          if (!javaObj) {
            return;
          }
          static const auto method =
              NucRnAndroidRuntime::javaClassLocal()
                  ->getMethod<void(jint)>("updateWatchedStatesFromNative");
          method(javaObj, static_cast<jint>(mask));
        });
      },
      ownerId_);

  {
    std::lock_guard<std::mutex> lock(state_->motionScheduleMutex);
    state_->lastMotionMode = NUC_RN_WAKE_OFF;
    state_->lastMotionSeq = 0;
  }

  NucRnRuntime::setPlatformMotionScheduler(
      [weakJava = std::move(weakJavaForSched), weakState = std::move(weakStateForSched)](
          uint8_t mode, double delayMs, uint64_t seq) {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return;
        }
        {
          // `NucChoreographerDriver.doFrame()` self-reposts while in `MODE_EVERY_FRAME`;
          // skip redundant `EVERY_FRAME -> EVERY_FRAME` JNI hops on every vsync while still
          // forwarding all mode transitions (`OFF`, `ONCE`, or `OFF/ONCE -> EVERY_FRAME`).
          std::lock_guard<std::mutex> lock(st->motionScheduleMutex);
          if (seq < st->lastMotionSeq) {
            return;
          }
          if (mode == NUC_RN_WAKE_EVERY_FRAME &&
              st->lastMotionMode == NUC_RN_WAKE_EVERY_FRAME) {
            st->lastMotionSeq = seq;
            return;
          }
          st->lastMotionMode = mode;
          st->lastMotionSeq = seq;
        }
        ThreadScope::WithClassLoader([&]() {
          auto javaObj = weakJava.lockLocal();
          if (!javaObj) {
            return;
          }
          static const auto method =
              NucRnAndroidRuntime::javaClassLocal()
                  ->getMethod<void(jint, jdouble, jlong)>("scheduleMotionFromNative");
          method(
              javaObj,
              static_cast<jint>(mode),
              static_cast<jdouble>(delayMs),
              static_cast<jlong>(seq));
        });
      },
      ownerId_);

  NucRnRuntime::setPlatformVisualBatchApplier(
      [weakJava = std::move(weakJavaForVisual), weakState = std::move(weakStateForVisual)](
          const std::vector<VisualFrameUpdate>& batch,
          std::vector<std::pair<SurfaceId, Tag>>& outFallbackNodes) -> bool {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return false;
        }
        bool ok = false;
        ThreadScope::WithClassLoader([&]() {
          auto javaObj = weakJava.lockLocal();
          if (!javaObj) {
            for (const auto& u : batch) {
              outFallbackNodes.emplace_back(u.surfaceId, u.tag);
            }
            return;
          }
          static const auto applyMethod =
              NucRnAndroidRuntime::javaClassLocal()
                  ->getMethod<jboolean(jint, alias_ref<ReadableNativeMap::javaobject>)>(
                      "applyMotionVisualPatchFromNative");
          ok = true;
          for (const auto& upd : batch) {
            folly::dynamic dyn = buildMotionVisualDynamic(
                upd.patch.patch,
                upd.baselineProps,
                upd.effPresentVisual,
                upd.inlineVisual,
                upd.inlineLayout,
                upd.effChangedVisual,
                upd.effResetVisual);
            if (!dyn.isObject() || dyn.empty()) {
              outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
              continue;
            }
            auto map = ReadableNativeMap::newObjectCxxArgs(std::move(dyn));
            const jboolean applied =
                applyMethod(javaObj, static_cast<jint>(upd.tag), map);
            if (applied == JNI_FALSE) {
              outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
            }
          }
        });
        return ok;
      },
      ownerId_);
}

local_ref<BindingsInstallerHolder::javaobject> NucRnAndroidRuntime::getBindingsInstallerCxx(
    alias_ref<JFabricUIManager::javaobject> fabricUIManager) {
  configurePlatformCallbacks();
  auto uiManager = extractUiManager(fabricUIManager);
  if (uiManager) {
    state_->uiManager = uiManager;
    NucRnRuntime::installHooks(uiManager, /*installFabricEventListener=*/false);
    NucRnRuntime::logLine(
        "[nucss-rn] android full: commit+mount hooks installed from getBindingsInstaller");
  }

  std::weak_ptr<AndroidRuntimeState> weakState = state_;
  return make_local(BindingsInstallerHolder::newObjectCxxArgs(
      [weakState, uiManager](jsi::Runtime& runtime) {
        auto st = weakState.lock();
        if (!st || st->destroyed.load(std::memory_order_acquire)) {
          return;
        }
        if (uiManager) {
          NucRnRuntime::ensureUiManagerAttached(uiManager, /*installFabricEventListener=*/false);
        }
        NucRnRuntime::installJsi(runtime, /*installFabricEventListener=*/false);
        st->jsiInstalled.store(true, std::memory_order_release);
        NucRnRuntime::logLine(
            "[nucss-rn] android full: JSI installed via TurboModuleWithJSIBindings");
      }));
}

jboolean NucRnAndroidRuntime::nativeInstallWithRuntime(
    alias_ref<JFabricUIManager::javaobject> fabricUIManager,
    jlong jsContextPtr) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return JNI_FALSE;
  }
  if (state_->jsiInstalled.load(std::memory_order_acquire)) {
    return JNI_TRUE;
  }
  configurePlatformCallbacks();
  auto uiManager = extractUiManager(fabricUIManager);
  if (!uiManager) {
    return JNI_FALSE;
  }
  state_->uiManager = uiManager;
  NucRnRuntime::installHooks(uiManager, /*installFabricEventListener=*/false);
  if (jsContextPtr != 0) {
    auto* runtime = reinterpret_cast<jsi::Runtime*>(jsContextPtr);
    NucRnRuntime::installJsi(*runtime, /*installFabricEventListener=*/false);
    state_->jsiInstalled.store(true, std::memory_order_release);
    NucRnRuntime::logLine("[nucss-rn] android full: hooks+JSI installed via fallback runtime ptr");
    return JNI_TRUE;
  }
  return JNI_FALSE;
}

jboolean NucRnAndroidRuntime::nativeHasPendingPreallocPatches() {
  return NucRnRegistry::instance().hasPendingPreallocPatches() ? JNI_TRUE : JNI_FALSE;
}

void NucRnAndroidRuntime::nativeDrainPreallocPatches() {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  auto items = NucRnRegistry::instance().drainPreallocPatches();
  if (items.empty()) {
    return;
  }
  auto javaObj = weakJavaPart_.lockLocal();
  if (!javaObj) {
    return;
  }
  static const auto applyBatchMethod =
      NucRnAndroidRuntime::javaClassLocal()
          ->getMethod<local_ref<JArrayInt>(
              alias_ref<JArrayInt>, alias_ref<ReadableNativeMap::javaobject>)>(
              "applyPreallocBatchFromNative");

  struct PreallocGroup {
    const folly::dynamic* propsPtr{nullptr};
    std::vector<size_t> itemIndices;
  };
  std::vector<PreallocGroup> groups;
  std::unordered_map<const folly::dynamic*, size_t> groupByPtr;
  groups.reserve(std::min<size_t>(items.size(), 32));

  for (size_t i = 0; i < items.size(); ++i) {
    const auto& props = items[i].props;
    if (!props || !props->isObject() || props->empty()) {
      continue;
    }
    auto [it, inserted] = groupByPtr.emplace(props.get(), groups.size());
    if (inserted) {
      groups.push_back(PreallocGroup{.propsPtr = props.get(), .itemIndices = {i}});
    } else {
      groups[it->second].itemIndices.push_back(i);
    }
  }

  std::vector<PendingPreallocPatch> unresolved;
  for (const auto& group : groups) {
    const size_t n = group.itemIndices.size();
    auto jTags = JArrayInt::newArray(n);
    {
      auto pinned = jTags->pin();
      for (size_t i = 0; i < n; ++i) {
        pinned[i] = static_cast<jint>(items[group.itemIndices[i]].tag);
      }
    }
    folly::dynamic propsCopy = *group.propsPtr;
    auto map = ReadableNativeMap::newObjectCxxArgs(std::move(propsCopy));
    auto failedIndices = applyBatchMethod(javaObj, jTags, map);
    if (failedIndices) {
      auto pinnedFailed = failedIndices->pin();
      for (size_t f = 0; f < pinnedFailed.size(); ++f) {
        const jint localIdx = pinnedFailed[f];
        if (localIdx < 0 || static_cast<size_t>(localIdx) >= n) {
          continue;
        }
        auto& item = items[group.itemIndices[static_cast<size_t>(localIdx)]];
        if (item.retries + 1 < NucRnRegistry::kMaxPreallocRetries) {
          item.retries++;
          unresolved.push_back(std::move(item));
        }
      }
    }
  }
  if (!unresolved.empty()) {
    NucRnRegistry::instance().requeueUnresolvedPreallocPatches(std::move(unresolved));
  }
}

void NucRnAndroidRuntime::nativeSetActiveTags(jint surfaceId, alias_ref<JArrayInt> tags) {
  if (!tags || state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  auto pinned = tags->pin();
  std::vector<Tag> vec;
  vec.reserve(pinned.size());
  for (size_t i = 0; i < pinned.size(); ++i) {
    vec.push_back(static_cast<Tag>(pinned[i]));
  }
  NucRnRuntime::setActiveTags(static_cast<SurfaceId>(surfaceId), vec);
}

void NucRnAndroidRuntime::nativeClearActiveSurface(jint surfaceId) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  NucRnRuntime::clearActiveSurface(static_cast<SurfaceId>(surfaceId));
}

void NucRnAndroidRuntime::nativeSetFocusedNode(jint surfaceId, jint oldTag, jint newTag) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  NucRnRuntime::setFocusedNode(
      static_cast<SurfaceId>(surfaceId), static_cast<Tag>(oldTag), static_cast<Tag>(newTag));
}

void NucRnAndroidRuntime::nativeSetHoverTags(jint surfaceId, alias_ref<JArrayInt> tags) {
  if (!tags || state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  auto pinned = tags->pin();
  std::vector<Tag> vec;
  vec.reserve(pinned.size());
  for (size_t i = 0; i < pinned.size(); ++i) {
    vec.push_back(static_cast<Tag>(pinned[i]));
  }
  NucRnRuntime::setHoverTags(static_cast<SurfaceId>(surfaceId), vec);
}

void NucRnAndroidRuntime::nativeClearHoverSurface(jint surfaceId) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  NucRnRuntime::clearHoverSurface(static_cast<SurfaceId>(surfaceId));
}

void NucRnAndroidRuntime::nativeUninstall() {
  state_->destroyed.store(true, std::memory_order_release);
  state_->jsiInstalled.store(false, std::memory_order_release);
  {
    std::lock_guard<std::mutex> lock(state_->motionScheduleMutex);
    state_->lastMotionMode = NUC_RN_WAKE_OFF;
    state_->lastMotionSeq = 0;
  }
  NucRnRuntime::clearPlatformHooksIfOwner(ownerId_);
  NucRnRuntime::uninstall();
}

void NucRnAndroidRuntime::nativeSetCallInvoker(
    alias_ref<CallInvokerHolder::javaobject> callInvokerHolder) {
  if (state_->destroyed.load(std::memory_order_acquire) || !callInvokerHolder) {
    return;
  }
  auto* cxxHolder = callInvokerHolder->cthis();
  if (cxxHolder == nullptr) {
    return;
  }
  auto invoker = cxxHolder->getCallInvoker();
  if (invoker) {
    NucRnRuntime::setCallInvoker(std::move(invoker));
  }
}

void NucRnAndroidRuntime::nativeSetColorRoles(
    jboolean dark,
    alias_ref<JArrayInt> roles) {
  if (state_->destroyed.load(std::memory_order_acquire) || !roles) {
    return;
  }
  auto pinned = roles->pin();
  if (pinned.size() != NUC_RN_COLOR_ROLE_COUNT) {
    return;
  }
  std::array<uint32_t, NUC_RN_COLOR_ROLE_COUNT> argb{};
  for (size_t i = 0; i < NUC_RN_COLOR_ROLE_COUNT; ++i) {
    argb[i] = static_cast<uint32_t>(pinned[i]);
  }
  NucRnRuntime::setColorRoles(dark == JNI_TRUE, argb.data(), argb.size());
}

void NucRnAndroidRuntime::nativeSetSafeAreaInsets(
    jfloat top,
    jfloat right,
    jfloat bottom,
    jfloat left) {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  NucRnRuntime::setSafeAreaInsets(top, right, bottom, left);
}

void NucRnAndroidRuntime::nativeOnMotionFrame() {
  if (state_->destroyed.load(std::memory_order_acquire)) {
    return;
  }
  try {
    NucRnMotion::instance().onFrame(NucRnMotion::nowMs());
  } catch (const std::exception& e) {
    NucRnRuntime::logLine(
        std::string("[nucss-rn] android nativeOnMotionFrame exception: ") + e.what());
  } catch (...) {
    NucRnRuntime::logLine("[nucss-rn] android nativeOnMotionFrame unknown exception");
  }
}

void NucRnAndroidRuntime::nativeRunMainCallback(alias_ref<jclass>, jlong fnPtr) {
  if (fnPtr == 0) {
    return;
  }
  auto fn = reinterpret_cast<void (*)()>(static_cast<uintptr_t>(fnPtr));
  try {
    fn();
  } catch (const std::exception& e) {
    NucRnRuntime::logLine(
        std::string("[nucss-rn] android nativeRunMainCallback exception: ") + e.what());
  } catch (...) {
    NucRnRuntime::logLine("[nucss-rn] android nativeRunMainCallback unknown exception");
  }
}

} // namespace nucss::rn::android
