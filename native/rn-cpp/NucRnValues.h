#pragma once

#include <atomic>
#include <cstdint>
#include <memory>
#include <mutex>
#include <string>
#include <utility>
#include <variant>

#include <ReactCommon/CallInvoker.h>
#include <jsi/jsi.h>

#include "nucss_rn.h"

namespace nucss::rnlite {

// Result of evaluating a CSS custom property via `nuc_rn_get_var`.
// Mirrors JS `CSSVariableValue = string | number | undefined` (colors formatted as `#rrggbbaa`).
using ComputedVarResult = std::variant<std::monostate, double, std::string>;

struct ValuesVersion {
  uint64_t root{1};
  uint64_t tree{1};
};

// Thread-safe dispatcher for `useCSSVariable` / `subscribeCSSValues` notifications and
// `nuc_rn_get_var` value formatting.
//
// Zero-UAF invariant across JS reload & `~HermesRuntime()`:
//   C++ NEVER stores `jsi::Function`, `jsi::Object`, `jsi::Value`, or `jsi::Runtime*`.
//   All JS callbacks live exclusively on Hermes's GC heap as `globalThis.__nucRnValuesCallback`,
//   looked up dynamically on the JS thread inside `CallInvoker::invokeAsync`.
//
// Lock ordering invariant (Req #4):
//   `invokerMutex_` is a strict Level-2 leaf mutex (`registryMutex_ -> invokerMutex_` allowed,
//   NEVER reversed). `invokerMutex_` is ALWAYS released before calling `invoker->invokeAsync(...)`
//   and before destroying any detached `CallInvoker`. `invokeAsync` is a `noexcept` non-reentrant
//   enqueue onto `RuntimeScheduler` that never calls back into `NucRnRegistry` or `UIManager`.
class NucRnValues {
 public:
  static NucRnValues& instance();

  // Attaches a CallInvoker for the current JS runtime session (bumps runtimeGeneration_).
  void attachCallInvoker(std::shared_ptr<facebook::react::CallInvoker> invoker);

  // Detaches CallInvoker on session teardown / JS reload (drops invoker outside invokerMutex_).
  void detach();

  // Enables/disables asynchronous CallInvoker delivery (0 native overhead when false).
  void setListenerActive(bool active) noexcept;
  bool isListenerActive() const noexcept {
    return listenerActive_.load(std::memory_order_acquire);
  }

  // Bumps monotonic root/tree versions and schedules at most 1 coalesced JS callback if active.
  void notifyRootChanged();
  void notifyTreeChanged();

  ValuesVersion version() const noexcept {
    return ValuesVersion{
        rootVersion_.load(std::memory_order_acquire),
        treeVersion_.load(std::memory_order_acquire),
    };
  }

  // Evaluates `name` on `(surfaceId, tag)` (`surfaceId = -1, tag = 0` for `:root`) under the
  // caller's `registryMutex_`. Formats `NUC_RN_VAR_COLOR` (`0xAARRGGBB`) as `#rrggbbaa`.
  static ComputedVarResult readVarLocked(
      const NucRnEngine* engine,
      int32_t surfaceId,
      int32_t tag,
      const std::string& name);

 private:
  NucRnValues() = default;

  void scheduleNotification();
  void dispatchOnJsThread(facebook::jsi::Runtime& rt, uint64_t expectedGeneration);

  std::atomic<uint64_t> rootVersion_{1};
  std::atomic<uint64_t> treeVersion_{1};
  std::atomic<uint64_t> runtimeGeneration_{0};
  std::atomic<bool> listenerActive_{false};
  std::atomic<bool> notifyPending_{false};

  std::mutex invokerMutex_;
  std::shared_ptr<facebook::react::CallInvoker> callInvoker_;
};

} // namespace nucss::rnlite
