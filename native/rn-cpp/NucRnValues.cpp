#include "NucRnValues.h"

#include <cstdio>

namespace nucss::rnlite {

NucRnValues& NucRnValues::instance() {
  static NucRnValues sInstance;
  return sInstance;
}

void NucRnValues::attachCallInvoker(std::shared_ptr<facebook::react::CallInvoker> invoker) {
  std::shared_ptr<facebook::react::CallInvoker> oldInvoker;
  bool shouldNotify = false;
  {
    std::lock_guard<std::mutex> lock(invokerMutex_);
    if (invoker && callInvoker_.get() == invoker.get()) {
      return;
    }
    const bool replacingExisting = (callInvoker_ != nullptr);
    runtimeGeneration_.fetch_add(1, std::memory_order_acq_rel);
    notifyPending_.store(false, std::memory_order_seq_cst);
    if (replacingExisting) {
      // Replacing a previous runtime/invoker: wait for the new JS session to re-subscribe.
      listenerActive_.store(false, std::memory_order_seq_cst);
    } else if (invoker != nullptr) {
      // Late attachment of the first CallInvoker: preserve an active JS listener and flush once.
      shouldNotify = listenerActive_.load(std::memory_order_seq_cst);
    }
    oldInvoker = std::move(callInvoker_);
    callInvoker_ = std::move(invoker);
  }
  // Destroy previous invoker strictly outside invokerMutex_.
  oldInvoker.reset();
  if (shouldNotify) {
    scheduleNotification();
  }
}

void NucRnValues::detach() {
  std::shared_ptr<facebook::react::CallInvoker> oldInvoker;
  {
    std::lock_guard<std::mutex> lock(invokerMutex_);
    runtimeGeneration_.fetch_add(1, std::memory_order_acq_rel);
    listenerActive_.store(false, std::memory_order_seq_cst);
    notifyPending_.store(false, std::memory_order_seq_cst);
    oldInvoker = std::move(callInvoker_);
  }
  // Destroy previous invoker strictly outside invokerMutex_.
  oldInvoker.reset();
}

void NucRnValues::setListenerActive(bool active) noexcept {
  listenerActive_.store(active, std::memory_order_seq_cst);
  if (!active) {
    notifyPending_.store(false, std::memory_order_seq_cst);
  }
}

void NucRnValues::notifyRootChanged() {
  rootVersion_.fetch_add(1, std::memory_order_seq_cst);
  scheduleNotification();
}

void NucRnValues::notifyTreeChanged() {
  treeVersion_.fetch_add(1, std::memory_order_seq_cst);
  scheduleNotification();
}

void NucRnValues::scheduleNotification() {
  if (!listenerActive_.load(std::memory_order_seq_cst)) {
    return;
  }
  if (notifyPending_.exchange(true, std::memory_order_seq_cst)) {
    return;
  }

  std::shared_ptr<facebook::react::CallInvoker> invoker;
  uint64_t generation = 0;
  {
    std::lock_guard<std::mutex> lock(invokerMutex_);
    invoker = callInvoker_;
    generation = runtimeGeneration_.load(std::memory_order_acquire);
  }

  if (!invoker) {
    notifyPending_.store(false, std::memory_order_seq_cst);
    return;
  }

  // Invoked strictly outside invokerMutex_. `invokeAsync` is noexcept and enqueues onto
  // RuntimeScheduler without re-entering NucRnRegistry or UIManager.
  invoker->invokeAsync([generation](facebook::jsi::Runtime& rt) {
    NucRnValues::instance().dispatchOnJsThread(rt, generation);
  });
}

void NucRnValues::dispatchOnJsThread(facebook::jsi::Runtime& rt, uint64_t expectedGeneration) {
  if (expectedGeneration != runtimeGeneration_.load(std::memory_order_acquire)) {
    return;
  }

  // Clear pending flag BEFORE reading versions (seq_cst Dekker pair with notify*Changed) so
  // concurrent mutations cannot be missed and mutations triggered during render can re-schedule.
  notifyPending_.store(false, std::memory_order_seq_cst);

  if (!listenerActive_.load(std::memory_order_seq_cst)) {
    return;
  }

  const uint64_t rootVer = rootVersion_.load(std::memory_order_seq_cst);
  const uint64_t treeVer = treeVersion_.load(std::memory_order_seq_cst);

  try {
    facebook::jsi::Object global = rt.global();
    facebook::jsi::Value cbVal = global.getProperty(rt, "__nucRnValuesCallback");
    if (!cbVal.isObject()) {
      return;
    }
    facebook::jsi::Object cbObj = cbVal.asObject(rt);
    if (!cbObj.isFunction(rt)) {
      return;
    }
    cbObj.asFunction(rt).call(rt, static_cast<double>(rootVer), static_cast<double>(treeVer));
  } catch (...) {
    // Swallow JS callback exceptions on the scheduler turn to avoid terminating the runtime.
  }
}

ComputedVarResult NucRnValues::readVarLocked(
    const NucRnEngine* engine,
    int32_t surfaceId,
    int32_t tag,
    const std::string& name) {
  if (engine == nullptr || name.size() < 2 || name[0] != '-' || name[1] != '-') {
    return std::monostate{};
  }

  NucRnVarValue val{};
  char stackBuf[256];
  const int32_t found = nuc_rn_get_var(
      engine,
      surfaceId,
      tag,
      name.data(),
      name.size(),
      &val,
      stackBuf,
      sizeof(stackBuf));
  if (found <= 0) {
    return std::monostate{};
  }

  switch (val.kind) {
    case NUC_RN_VAR_COLOR: {
      // `val.color` is packed as 0xAARRGGBB; JS contract requires 8-digit `#rrggbbaa`.
      const uint32_t c = val.color;
      const unsigned a = (c >> 24u) & 0xffu;
      const unsigned r = (c >> 16u) & 0xffu;
      const unsigned g = (c >> 8u) & 0xffu;
      const unsigned b = c & 0xffu;
      char hex[10];
      std::snprintf(hex, sizeof(hex), "#%02x%02x%02x%02x", r, g, b, a);
      return std::string(hex, 9);
    }
    case NUC_RN_VAR_NUMBER:
      return static_cast<double>(val.number);
    case NUC_RN_VAR_TEXT: {
      const size_t len = static_cast<size_t>(val.text_len);
      if (len < sizeof(stackBuf)) {
        return std::string(stackBuf, len);
      }
      // Retry with exact heap capacity for long computed CSS values (e.g. font stacks).
      std::string heapBuf(len + 1, '\0');
      NucRnVarValue retryVal{};
      const int32_t retryFound = nuc_rn_get_var(
          engine,
          surfaceId,
          tag,
          name.data(),
          name.size(),
          &retryVal,
          heapBuf.data(),
          heapBuf.size());
      if (retryFound <= 0 || retryVal.kind != NUC_RN_VAR_TEXT) {
        return std::monostate{};
      }
      heapBuf.resize(static_cast<size_t>(retryVal.text_len));
      return heapBuf;
    }
    default:
      return std::monostate{};
  }
}

} // namespace nucss::rnlite
