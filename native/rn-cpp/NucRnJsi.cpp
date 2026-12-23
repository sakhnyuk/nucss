#include "NucRnJsi.h"

#include <array>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <limits>
#include <optional>
#include <string>
#include <vector>

#ifdef __ANDROID__
#include <react/featureflags/ReactNativeFeatureFlags.h>
#endif
#include <react/renderer/core/ShadowNode.h>
#include <react/renderer/scheduler/Scheduler.h>
#include <react/renderer/uimanager/UIManagerBinding.h>

#include "NucRnMotion.h"
#include "NucRnRegistry.h"
#include "NucRnRuntime.h"
/* === rn-js-api === */
#include "NucRnValues.h"
/* === /rn-js-api === */
#include "nucss_rn.h"

namespace nucss::rnlite {

namespace {

using namespace facebook;

std::optional<std::string> readOptionalString(jsi::Runtime& rt, const jsi::Value& val) {
  if (val.isString()) {
    return val.asString(rt).utf8(rt);
  }
  return std::nullopt;
}

bool decodeBase64(const std::string& input, std::vector<uint8_t>& out) {
  static constexpr int8_t kTable[128] = {
      -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
      -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
      -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 62, -1, -1, -1, 63,
      52, 53, 54, 55, 56, 57, 58, 59, 60, 61, -1, -1, -1, -1, -1, -1,
      -1,  0,  1,  2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14,
      15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, -1, -1, -1, -1, -1,
      -1, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40,
      41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, -1, -1, -1, -1, -1,
  };
  const size_t len = input.size();
  if (len == 0) {
    out.clear();
    return true;
  }
  if ((len & 3u) != 0) {
    return false;
  }
  size_t pad = 0;
  if (input[len - 1] == '=') {
    pad = (input[len - 2] == '=') ? 2 : 1;
  }
  const size_t outLen = (len >> 2) * 3 - pad;
  out.resize(outLen);
  size_t outIdx = 0;
  for (size_t i = 0; i < len; i += 4) {
    const unsigned char c0 = static_cast<unsigned char>(input[i]);
    const unsigned char c1 = static_cast<unsigned char>(input[i + 1]);
    const unsigned char c2 = static_cast<unsigned char>(input[i + 2]);
    const unsigned char c3 = static_cast<unsigned char>(input[i + 3]);
    const int8_t v0 = (c0 < 128) ? kTable[c0] : -1;
    const int8_t v1 = (c1 < 128) ? kTable[c1] : -1;
    const bool isLast = (i + 4 == len);
    const int8_t v2 = (isLast && pad == 2) ? 0 : ((c2 < 128) ? kTable[c2] : -1);
    const int8_t v3 = (isLast && pad >= 1) ? 0 : ((c3 < 128) ? kTable[c3] : -1);
    if (v0 < 0 || v1 < 0 || v2 < 0 || v3 < 0) {
      return false;
    }
    const uint32_t triple =
        (static_cast<uint32_t>(v0) << 18) | (static_cast<uint32_t>(v1) << 12) |
        (static_cast<uint32_t>(v2) << 6) | static_cast<uint32_t>(v3);
    out[outIdx++] = static_cast<uint8_t>((triple >> 16) & 0xffu);
    if (outIdx < outLen) {
      out[outIdx++] = static_cast<uint8_t>((triple >> 8) & 0xffu);
    }
    if (outIdx < outLen) {
      out[outIdx++] = static_cast<uint8_t>(triple & 0xffu);
    }
  }
  return true;
}

bool readSafeSizeT(const jsi::Value& val, size_t maxVal, size_t& out) {
  if (!val.isNumber()) {
    return false;
  }
  const double d = val.asNumber();
  if (!std::isfinite(d) || d < 0.0 || d > static_cast<double>(maxVal)) {
    return false;
  }
  out = static_cast<size_t>(d);
  return true;
}

uint64_t readSafeUint64(const jsi::Value& val, uint64_t fallback = 0) {
  if (!val.isNumber()) {
    return fallback;
  }
  const double d = val.asNumber();
  if (!std::isfinite(d) || d < 0.0 || d >= 18446744073709551616.0) {
    return fallback;
  }
  return static_cast<uint64_t>(d);
}

int32_t readSafeInt32(const jsi::Value& val, int32_t fallback = 0) {
  if (!val.isNumber()) {
    return fallback;
  }
  const double d = val.asNumber();
  if (!std::isfinite(d) || d < static_cast<double>(std::numeric_limits<int32_t>::min()) ||
      d > static_cast<double>(std::numeric_limits<int32_t>::max())) {
    return fallback;
  }
  return static_cast<int32_t>(d);
}

void maybeLazyAttachUiManager(jsi::Runtime& rt, bool installFabricEventListener) {
  if (NucRnRuntime::hasUiManager()) {
    return;
  }
  auto binding = facebook::react::UIManagerBinding::getBinding(rt);
  if (!binding) {
    return;
  }
  // Obtain the real std::shared_ptr<UIManager> owned by Scheduler (never alias UIManagerBinding).
  auto* delegate = binding->getUIManager().getDelegate();
  auto* scheduler = dynamic_cast<facebook::react::Scheduler*>(delegate);
  if (scheduler == nullptr) {
    return;
  }
  auto uiManager = scheduler->getUIManager();
  if (uiManager &&
      NucRnRuntime::ensureUiManagerAttached(std::move(uiManager), installFabricEventListener)) {
    NucRnRuntime::logLine("[nucss-rn] lazily attached UIManager from Scheduler");
  }
}

class NucRnHostObject final : public jsi::HostObject {
 public:
  explicit NucRnHostObject(bool installFabricEventListener)
      : installFabricEventListener_(installFabricEventListener) {
#ifdef __ANDROID__
    auto& reg = NucRnRegistry::instance();
    std::lock_guard lock(reg.mutex());
    binding_ = ++reg.mountBinding;
#endif
  }

  std::vector<jsi::PropNameID> getPropertyNames(jsi::Runtime& rt) override {
    static const char* kNames[] = {
        "abiVersion",
        "registerStyles",
        "setNodeMeta",
        "setNodeMetaBatch",
        "setRootAttr",
        "setEnvironment",
        "setSafeAreaInsets",
        "getMetrics",
        "resetMetrics",
        "setPhaseMetrics",
        "setDisableSkip",
        "inspectNode",
        "log",
        "registerTarget",
        "setRootClasses",
        "setRootVar",
        "getVar",
        "setColorRoles",
        "setAccessibility",
        "isDark",
        "setValuesListenerActive",
        "getValuesVersion",
        "setNodeMotionEvents",
        "setMotionEventsListenerActive",
        "resetMotion",
        "getMotionMetrics",
    };
    std::vector<jsi::PropNameID> names;
    names.reserve(sizeof(kNames) / sizeof(kNames[0]));
    for (const char* n : kNames) {
      names.push_back(jsi::PropNameID::forAscii(rt, n));
    }
    return names;
  }

  jsi::Value get(jsi::Runtime& rt, const jsi::PropNameID& name) override {
    const std::string prop = name.utf8(rt);
    const bool installEventListener = installFabricEventListener_;

    // Readonly numeric property matching packages/rn-lite/src/nativeRuntime.ts (`abiVersion: number`).
    if (prop == "abiVersion") {
      return jsi::Value(static_cast<int>(nuc_rn_abi_version()));
    }

    if (prop == "registerStyles") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          1,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 1) {
              return jsi::Value(false);
            }
            FontAliases aliases;
            if (count > 1 && args[1].isObject()) {
              auto table = args[1].asObject(rt);
              auto names = table.getPropertyNames(rt);
              const auto n = names.size(rt);
              for (size_t i = 0; i < n; ++i) {
                auto key = names.getValueAtIndex(rt, i).getString(rt);
                auto value = table.getProperty(rt, key);
                if (!value.isObject() || !value.asObject(rt).isArray(rt)) return jsi::Value(false);
                auto slots = value.asObject(rt).asArray(rt);
                FontFaces faces;
                if (slots.size(rt) != faces.size()) return jsi::Value(false);
                for (size_t j = 0; j < faces.size(); ++j) {
                  auto face = slots.getValueAtIndex(rt, j);
                  if (!face.isString()) return jsi::Value(false);
                  faces[j] = face.getString(rt).utf8(rt);
                }
                aliases.emplace(key.utf8(rt), std::move(faces));
              }
            }
            if (args[0].isString()) {
              std::vector<uint8_t> decoded;
              if (!decodeBase64(args[0].asString(rt).utf8(rt), decoded)) {
                return jsi::Value(false);
              }
              return jsi::Value(
                  NucRnRuntime::registerStyles(decoded.data(), decoded.size(), std::move(aliases)));
            }
            if (args[0].isObject()) {
              jsi::Object obj = args[0].asObject(rt);
              if (obj.isArrayBuffer(rt)) {
                jsi::ArrayBuffer ab = obj.getArrayBuffer(rt);
                return jsi::Value(NucRnRuntime::registerStyles(ab.data(rt), ab.size(rt), std::move(aliases)));
              }
              if (obj.hasProperty(rt, "buffer")) {
                jsi::Value bufVal = obj.getProperty(rt, "buffer");
                if (bufVal.isObject() && bufVal.asObject(rt).isArrayBuffer(rt)) {
                  jsi::ArrayBuffer ab = bufVal.asObject(rt).getArrayBuffer(rt);
                  const size_t sz = ab.size(rt);
                  size_t offset = 0;
                  size_t byteLen = sz;
                  bool validBounds = true;
                  if (obj.hasProperty(rt, "byteOffset")) {
                    validBounds = readSafeSizeT(obj.getProperty(rt, "byteOffset"), sz, offset);
                  }
                  if (validBounds && obj.hasProperty(rt, "byteLength")) {
                    validBounds = readSafeSizeT(obj.getProperty(rt, "byteLength"), sz, byteLen);
                  }
                  if (validBounds && offset <= sz && byteLen <= sz - offset) {
                    return jsi::Value(
                        NucRnRuntime::registerStyles(ab.data(rt) + offset, byteLen, std::move(aliases)));
                  }
                }
              }
            }
            return jsi::Value(false);
          });
    }

#ifdef __ANDROID__
#if __has_include(<react/renderer/components/text/SelectableParagraphShadowNode.h>)
    // RN splits Android paragraphs between two managers when prepared layout is enabled.
    if (prop == "__useSelectableText") {
      return jsi::Value(react::ReactNativeFeatureFlags::enablePreparedTextLayout());
    }
#endif
    if (prop == "__captureMount" && supportsAndroidMountPairs()) {
      return jsi::Function::createFromHostFunction(
          rt, name, 3,
          [binding = binding_, installEventListener](
              jsi::Runtime& rt, const jsi::Value&, const jsi::Value* args, size_t count) {
            if (binding != NucRnRegistry::instance().mountBinding.load(std::memory_order_acquire)) {
              return jsi::Value::undefined();
            }
            auto unwrap = [&](const jsi::Value& value) -> std::shared_ptr<const react::ShadowNode> {
              if (!value.isObject()) return {};
              auto obj = value.asObject(rt);
              if (!obj.hasNativeState<react::ShadowNodeWrapper>(rt)) return {};
              auto wrapper = obj.getNativeState<react::ShadowNodeWrapper>(rt);
              return wrapper ? wrapper->shadowNode : nullptr;
            };
            if (count != 1 && count != 3) return jsi::Value::undefined();
            auto next = unwrap(args[0]);
            if (!next) return jsi::Value::undefined();
            auto prev = count == 3 ? unwrap(args[1]) : nullptr;
            if (count == 3 && (!prev || !args[2].isObject())) return jsi::Value::undefined();
            maybeLazyAttachUiManager(rt, installEventListener);
            if (NucRnRuntime::hasUiManager()) {
              captureAndroidMount(binding, *next, prev.get(), [&] {
                std::vector<std::string> keys;
                if (count != 3) return keys;
                auto payload = args[2].asObject(rt);
                auto names = payload.getPropertyNames(rt);
                const auto size = names.size(rt);
                keys.reserve(size);
                for (size_t i = 0; i < size; ++i) {
                  // Match JSIDynamic's enumerable keys, including inherited ones.
                  // Undefined is omitted by RN. A merged rawProps value for that
                  // key may still belong to CSS on the previous clone.
                  auto key = names.getValueAtIndex(rt, i).getString(rt);
                  if (payload.getProperty(rt, key).isUndefined()) continue;
                  keys.push_back(key.utf8(rt));
                }
                return keys;
              });
            }
            return jsi::Value::undefined();
          });
    }
#endif

    if (prop == "setNodeMeta") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          9,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 9) {
              return jsi::Value::undefined();
            }
            const auto tag = static_cast<facebook::react::Tag>(readSafeInt32(args[0], 0));
            const auto surfaceId =
                static_cast<facebook::react::SurfaceId>(readSafeInt32(args[1], 0));
            const auto revision = readSafeUint64(args[2], 0);

            std::shared_ptr<const facebook::react::ShadowNode> shadowNode;
            if (args[3].isObject()) {
              jsi::Object wrapperObj = args[3].asObject(rt);
              if (wrapperObj.hasNativeState<facebook::react::ShadowNodeWrapper>(rt)) {
                auto wrapper =
                    wrapperObj.getNativeState<facebook::react::ShadowNodeWrapper>(rt);
                if (wrapper && wrapper->shadowNode) {
                  shadowNode = wrapper->shadowNode;
                }
              }
            }

            const auto className = readOptionalString(rt, args[4]);
            const auto attrsEncoded = readOptionalString(rt, args[5]);
            const auto inlineVarsEncoded = readOptionalString(rt, args[6]);
            const int32_t inlineFlags = readSafeInt32(args[7], -1);
            const auto inlineStyleKeys = readOptionalString(rt, args[8]);

            NucRnRegistry::instance().onSetNodeMeta(
                tag,
                surfaceId,
                revision,
                shadowNode,
                className,
                attrsEncoded,
                inlineVarsEncoded,
                inlineFlags,
                inlineStyleKeys);
            return jsi::Value::undefined();
          });
    }

    if (prop == "setNodeMetaBatch") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          6,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 6) {
              return jsi::Value(false);
            }
            constexpr size_t kMaxClassTable = ClassMetaTable<SharedNodeMeta>::kMaxClasses;
            constexpr size_t kMaxBatchItems = 65536;
            size_t expectedBaseClassId = 0;
            bool replaceTable = false;
            if (args[0].isNumber() && args[0].asNumber() == -1.0) {
              replaceTable = true;
            } else if (!readSafeSizeT(args[0], kMaxClassTable, expectedBaseClassId)) {
              return jsi::Value(false);
            }

            std::vector<std::string> newClasses;
            if (!args[1].isNull() && !args[1].isUndefined()) {
              if (!args[1].isObject()) {
                return jsi::Value(false);
              }
              jsi::Object clsObj = args[1].asObject(rt);
              if (!clsObj.isArray(rt)) {
                return jsi::Value(false);
              }
              jsi::Array clsArr = clsObj.asArray(rt);
              const size_t newCount = clsArr.size(rt);
              if (newCount > kMaxClassTable) {
                return jsi::Value(false);
              }
              newClasses.reserve(newCount);
              for (size_t i = 0; i < newCount; ++i) {
                jsi::Value entry = clsArr.getValueAtIndex(rt, i);
                if (!entry.isString()) {
                  return jsi::Value(false);
                }
                newClasses.push_back(entry.asString(rt).utf8(rt));
              }
            }

            const uint64_t baseRevision = readSafeUint64(args[2], 0);
            size_t itemCount = 0;
            if (!readSafeSizeT(args[3], kMaxBatchItems, itemCount)) {
              return jsi::Value(false);
            }

            std::vector<NucRnRegistry::FastNodeMetaBatchItem> items;
            if (itemCount > 0) {
              if (!args[4].isObject() || !args[5].isObject()) {
                return jsi::Value(false);
              }
              jsi::Object wrappersObj = args[4].asObject(rt);
              if (!wrappersObj.isArray(rt)) {
                return jsi::Value(false);
              }
              jsi::Array wrappersArr = wrappersObj.asArray(rt);
              if (wrappersArr.size(rt) < itemCount) {
                return jsi::Value(false);
              }

              // Copy packed int32 payload out of the JSI ArrayBuffer before touching `wrappersArr`
              // so no raw ArrayBuffer pointer outlives its `jsi::ArrayBuffer` handle across JSI calls.
              const size_t requiredInts = itemCount * 4u;
              const size_t requiredBytes = requiredInts * sizeof(int32_t);
              std::vector<int32_t> packedCopy(requiredInts);
              {
                jsi::Object packedObj = args[5].asObject(rt);
                if (packedObj.isArrayBuffer(rt)) {
                  jsi::ArrayBuffer ab = packedObj.getArrayBuffer(rt);
                  const uint8_t* dataPtr = ab.data(rt);
                  if (dataPtr == nullptr || ab.size(rt) < requiredBytes) {
                    return jsi::Value(false);
                  }
                  std::memcpy(packedCopy.data(), dataPtr, requiredBytes);
                } else if (packedObj.hasProperty(rt, "buffer")) {
                  jsi::Value bufVal = packedObj.getProperty(rt, "buffer");
                  if (!bufVal.isObject() || !bufVal.asObject(rt).isArrayBuffer(rt)) {
                    return jsi::Value(false);
                  }
                  jsi::ArrayBuffer ab = bufVal.asObject(rt).getArrayBuffer(rt);
                  const size_t sz = ab.size(rt);
                  size_t offset = 0;
                  size_t byteLen = sz;
                  if (packedObj.hasProperty(rt, "BYTES_PER_ELEMENT")) {
                    jsi::Value bpeVal = packedObj.getProperty(rt, "BYTES_PER_ELEMENT");
                    if (!bpeVal.isNumber() ||
                        bpeVal.asNumber() != static_cast<double>(sizeof(int32_t))) {
                      return jsi::Value(false);
                    }
                  }
                  if (packedObj.hasProperty(rt, "byteOffset") &&
                      !readSafeSizeT(packedObj.getProperty(rt, "byteOffset"), sz, offset)) {
                    return jsi::Value(false);
                  }
                  if (packedObj.hasProperty(rt, "byteLength") &&
                      !readSafeSizeT(packedObj.getProperty(rt, "byteLength"), sz, byteLen)) {
                    return jsi::Value(false);
                  }
                  if ((offset % sizeof(int32_t)) != 0 || offset > sz || byteLen > sz - offset ||
                      byteLen < requiredBytes) {
                    return jsi::Value(false);
                  }
                  const uint8_t* dataPtr = ab.data(rt);
                  if (dataPtr == nullptr) {
                    return jsi::Value(false);
                  }
                  std::memcpy(packedCopy.data(), dataPtr + offset, requiredBytes);
                } else {
                  return jsi::Value(false);
                }
              }

              items.resize(itemCount);
              for (size_t i = 0; i < itemCount; ++i) {
                const size_t off = i * 4u;
                auto& item = items[i];
                item.tag = static_cast<facebook::react::Tag>(packedCopy[off]);
                item.surfaceId = static_cast<facebook::react::SurfaceId>(packedCopy[off + 1]);
                item.classId = static_cast<uint32_t>(packedCopy[off + 2]);
                item.inlineFlags = packedCopy[off + 3];
                item.jsRevision = baseRevision + i;

                jsi::Value wVal = wrappersArr.getValueAtIndex(rt, i);
                if (wVal.isObject()) {
                  jsi::Object wrapperObj = wVal.asObject(rt);
                  if (wrapperObj.hasNativeState<facebook::react::ShadowNodeWrapper>(rt)) {
                    auto wrapper =
                        wrapperObj.getNativeState<facebook::react::ShadowNodeWrapper>(rt);
                    if (wrapper && wrapper->shadowNode) {
                      item.shadowNode = wrapper->shadowNode;
                    }
                  }
                }
              }
            }

            return jsi::Value(NucRnRegistry::instance().onSetNodeMetaBatch(
                expectedBaseClassId, replaceTable, newClasses, std::move(items)));
          });
    }

    if (prop == "setRootAttr") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          2,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 2 || !args[0].isString()) {
              return jsi::Value::undefined();
            }
            const std::string key = args[0].asString(rt).utf8(rt);
            std::optional<std::string> value;
            if (args[1].isString()) {
              value = args[1].asString(rt).utf8(rt);
            }
            NucRnRuntime::setRootAttr(key, value);
            return jsi::Value::undefined();
          });
    }

    if (prop == "setEnvironment") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          1,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 1 || !args[0].isObject()) {
              return jsi::Value::undefined();
            }
            jsi::Object env = args[0].asObject(rt);
            auto readFloat = [&](const char* k, float def) -> float {
              if (!env.hasProperty(rt, k)) return def;
              jsi::Value v = env.getProperty(rt, k);
              if (!v.isNumber()) return def;
              const double d = v.asNumber();
              return std::isfinite(d) ? static_cast<float>(d) : def;
            };
            const float width = readFloat("width", 390.0f);
            const float height = readFloat("height", 844.0f);
            const float scale = readFloat("scale", 2.0f);
            const float fontScale = readFloat("fontScale", 1.0f);
            bool dark = false;
            if (env.hasProperty(rt, "colorScheme")) {
              jsi::Value cs = env.getProperty(rt, "colorScheme");
              if (cs.isString()) {
                dark = (cs.asString(rt).utf8(rt) == "dark");
              }
            }
            NucRnRuntime::setEnvironment(width, height, scale, fontScale, dark);
            return jsi::Value::undefined();
          });
    }

    if (prop == "setSafeAreaInsets") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          4,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 4 || !args[0].isNumber() || !args[1].isNumber() || !args[2].isNumber() ||
                !args[3].isNumber()) {
              return jsi::Value::undefined();
            }
            const double top = args[0].asNumber();
            const double right = args[1].asNumber();
            const double bottom = args[2].asNumber();
            const double left = args[3].asNumber();
            if (!std::isfinite(top) || !std::isfinite(right) || !std::isfinite(bottom) ||
                !std::isfinite(left)) {
              return jsi::Value::undefined();
            }
            NucRnRuntime::setSafeAreaInsets(
                static_cast<float>(top),
                static_cast<float>(right),
                static_cast<float>(bottom),
                static_cast<float>(left));
            return jsi::Value::undefined();
          });
    }

    if (prop == "getMetrics") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          0,
          [](jsi::Runtime& rt, const jsi::Value&, const jsi::Value*, size_t) -> jsi::Value {
            auto snap = NucRnRegistry::instance().getMetricsSnapshot();
            jsi::Object out(rt);
            out.setProperty(rt, "abiVersion", static_cast<double>(snap.abiVersion));
            out.setProperty(rt, "ruleCount", static_cast<double>(snap.ruleCount));
            out.setProperty(rt, "surfaceCount", static_cast<double>(snap.surfaceCount));
            out.setProperty(rt, "nodeCount", static_cast<double>(snap.nodeCount));
            out.setProperty(rt, "metaCount", static_cast<double>(snap.metaCount));
            out.setProperty(
                rt, "lastCommitLayoutChanged", static_cast<double>(snap.lastCommitLayoutChanged));

            jsi::Array commits(rt, snap.lastCommits.size());
            for (size_t i = 0; i < snap.lastCommits.size(); ++i) {
              const auto& c = snap.lastCommits[i];
              jsi::Object o(rt);
              o.setProperty(rt, "commitIndex", static_cast<double>(c.commitIndex));
              o.setProperty(rt, "surfaceId", static_cast<double>(c.surfaceId));
              o.setProperty(rt, "totalNodes", static_cast<double>(c.totalNodes));
              o.setProperty(rt, "visitedNodes", static_cast<double>(c.visitedNodes));
              o.setProperty(rt, "skippedSubtrees", static_cast<double>(c.skippedSubtrees));
              o.setProperty(rt, "changedNodes", static_cast<double>(c.changedNodes));
              o.setProperty(rt, "propsCloned", static_cast<double>(c.propsCloned));
              o.setProperty(rt, "fastPathCloned", static_cast<double>(c.fastPathCloned));
              o.setProperty(rt, "totalUs", c.totalUs);
              o.setProperty(rt, "diffWalkUs", c.diffWalkUs);
              o.setProperty(rt, "engineUs", c.engineUs);
              o.setProperty(rt, "cloneUs", c.cloneUs);
              o.setProperty(rt, "wasSkippedFastPath", c.wasSkippedFastPath);
              o.setProperty(rt, "newNodes", static_cast<double>(c.newNodes));
              o.setProperty(rt, "removedNodes", static_cast<double>(c.removedNodes));
              o.setProperty(rt, "upsertedNodes", static_cast<double>(c.upsertedNodes));
              o.setProperty(rt, "undoOps", static_cast<double>(c.undoOps));
              o.setProperty(
                  rt,
                  "pendingMetaSweepIterations",
                  static_cast<double>(c.pendingMetaSweepIterations));
              if (c.hasLayout) {
                const auto& l = c.layout;
                jsi::Object lo(rt);
                lo.setProperty(rt, "measureCalls", static_cast<double>(l.measureCalls));
                lo.setProperty(rt, "layoutCalls", static_cast<double>(l.layoutCalls));
                lo.setProperty(rt, "measureUs", l.measureUs);
                lo.setProperty(rt, "layoutUs", l.layoutUs);
                lo.setProperty(rt, "rustUs", l.rustUs);
                lo.setProperty(rt, "applyFramesUs", l.applyFramesUs);
                lo.setProperty(rt, "foreignLeafProbes", static_cast<double>(l.foreignLeafProbes));
                lo.setProperty(
                    rt,
                    "foreignLeafProbeReentrant",
                    static_cast<double>(l.foreignLeafProbeReentrant));
                lo.setProperty(
                    rt, "foreignLeafCacheHits", static_cast<double>(l.foreignLeafCacheHits));
                lo.setProperty(
                    rt, "foreignLeafReLayouts", static_cast<double>(l.foreignLeafReLayouts));
                lo.setProperty(rt, "foreignLeafReuses", static_cast<double>(l.foreignLeafReuses));
                lo.setProperty(rt, "fingerprintWalks", static_cast<double>(l.fingerprintWalks));
                lo.setProperty(rt, "cssChildClones", static_cast<double>(l.cssChildClones));
                lo.setProperty(rt, "cssChildInPlace", static_cast<double>(l.cssChildInPlace));
                lo.setProperty(
                    rt,
                    "followUpCommitsScheduled",
                    static_cast<double>(l.followUpCommitsScheduled));
                o.setProperty(rt, "layout", std::move(lo));
              }
              commits.setValueAtIndex(rt, i, std::move(o));
            }
            out.setProperty(rt, "lastCommits", std::move(commits));
            return out;
          });
    }

    if (prop == "resetMetrics") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          0,
          [](jsi::Runtime&, const jsi::Value&, const jsi::Value*, size_t) -> jsi::Value {
            NucRnRegistry::instance().resetMetrics();
            return jsi::Value::undefined();
          });
    }

    if (prop == "setPhaseMetrics") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          1,
          [](jsi::Runtime&, const jsi::Value&, const jsi::Value* args, size_t count) -> jsi::Value {
            if (count >= 1 && args[0].isBool()) {
              NucRnPhaseMetrics::instance().setEnabled(args[0].getBool());
            }
            return jsi::Value(NucRnPhaseMetrics::instance().isEnabled());
          });
    }

    if (prop == "setDisableSkip") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          1,
          [](jsi::Runtime&, const jsi::Value&, const jsi::Value* args, size_t count) -> jsi::Value {
            if (count >= 1 && args[0].isBool()) {
              NucRnRegistry::instance().setDisableSkip(args[0].getBool());
            }
            return jsi::Value(NucRnRegistry::instance().isDisableSkip());
          });
    }

    if (prop == "inspectNode") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          2,
          [](jsi::Runtime& rt, const jsi::Value&, const jsi::Value* args, size_t count) -> jsi::Value {
            if (count < 1 || !args[0].isNumber()) {
              return jsi::Value::null();
            }
            const auto tag = static_cast<facebook::react::Tag>(readSafeInt32(args[0], 0));
            if (tag <= 0) {
              return jsi::Value::null();
            }
            std::optional<facebook::react::SurfaceId> sid;
            if (count >= 2 && args[1].isNumber()) {
              const int32_t parsedSid = readSafeInt32(args[1], -1);
              if (parsedSid >= 0) {
                sid = static_cast<facebook::react::SurfaceId>(parsedSid);
              }
            }
            const NodeInspection info = NucRnRuntime::inspectNode(tag, sid);
            jsi::Object o(rt);
            o.setProperty(rt, "found", info.found);
            o.setProperty(rt, "tag", static_cast<double>(info.tag));
            o.setProperty(rt, "surfaceId", static_cast<double>(info.surfaceId));
            o.setProperty(
                rt, "componentName", jsi::String::createFromUtf8(rt, info.componentName));
            o.setProperty(rt, "className", jsi::String::createFromUtf8(rt, info.className));
            o.setProperty(
                rt, "inlineStyleKeys", jsi::String::createFromUtf8(rt, info.inlineStyleKeys));
            o.setProperty(rt, "inlineFlags", static_cast<double>(info.inlineFlags));
            o.setProperty(
                rt, "shadowNativeId", jsi::String::createFromUtf8(rt, info.shadowNativeId));
            if (info.platformNativeId.has_value()) {
              o.setProperty(
                  rt,
                  "platformNativeId",
                  jsi::String::createFromUtf8(rt, *info.platformNativeId));
            } else {
              o.setProperty(rt, "platformNativeId", jsi::Value::null());
            }
            o.setProperty(rt, "presentLayoutMask", static_cast<double>(info.presentLayoutMask));
            o.setProperty(rt, "presentVisualMask", static_cast<double>(info.presentVisualMask));
            o.setProperty(rt, "presentTextMask", static_cast<double>(info.presentTextMask));
            o.setProperty(rt, "appliedVisualMask", static_cast<double>(info.appliedVisualMask));
            o.setProperty(rt, "watchedStates", static_cast<double>(info.watchedStates));
            o.setProperty(rt, "backgroundColor", static_cast<double>(info.backgroundColor));
            o.setProperty(rt, "color", static_cast<double>(info.color));
            o.setProperty(rt, "tintColor", static_cast<double>(info.tintColor));
            o.setProperty(rt, "forcedNonCollapsable", info.forcedNonCollapsable);
            o.setProperty(rt, "firstSeenCommit", static_cast<double>(info.firstSeenCommit));
            o.setProperty(rt, "firstStyledCommit", static_cast<double>(info.firstStyledCommit));
            if (info.cssView.has_value()) {
              const CssViewInspection& cv = *info.cssView;
              jsi::Object cvo(rt);
              cvo.setProperty(rt, "hasState", cv.hasState);
              cvo.setProperty(rt, "yogaPassthrough", cv.yogaPassthrough);
              cvo.setProperty(rt, "yogaBlock", cv.yogaBlock);
              cvo.setProperty(rt, "nativePaint", cv.nativePaint);
              cvo.setProperty(rt, "islandRoot", cv.islandRoot);
              cvo.setProperty(rt, "formsView", cv.formsView);
              o.setProperty(rt, "cssView", std::move(cvo));
            } else {
              o.setProperty(rt, "cssView", jsi::Value::null());
            }
            return o;
          });
    }

    if (prop == "log") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          1,
          [](jsi::Runtime& rt, const jsi::Value&, const jsi::Value* args, size_t count) -> jsi::Value {
            if (count >= 1 && args[0].isString()) {
              NucRnRuntime::logLine(args[0].asString(rt).utf8(rt));
            }
            return jsi::Value::undefined();
          });
    }

    if (prop == "registerTarget") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          4,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 4 || !args[0].isString() || !args[1].isNumber() || !args[2].isNumber() ||
                !args[3].isString()) {
              return jsi::Value(false);
            }
            const std::string componentName = args[0].asString(rt).utf8(rt);
            const uint32_t componentKind =
                static_cast<uint32_t>(std::max<int32_t>(0, readSafeInt32(args[1], 0)));
            const uint32_t flags =
                static_cast<uint32_t>(std::max<int32_t>(0, readSafeInt32(args[2], 0)));
            const std::string mappingsEncoded = args[3].asString(rt).utf8(rt);
            return jsi::Value(NucRnRuntime::registerTarget(
                componentName, componentKind, flags, mappingsEncoded));
          });
    }

    if (prop == "setRootClasses") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          1,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 1 || !args[0].isString()) {
              return jsi::Value::undefined();
            }
            NucRnRuntime::setRootClasses(args[0].asString(rt).utf8(rt));
            return jsi::Value::undefined();
          });
    }

    if (prop == "setRootVar") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          2,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 2 || !args[0].isString()) {
              return jsi::Value(false);
            }
            const std::string varName = args[0].asString(rt).utf8(rt);
            std::optional<std::string> value;
            if (args[1].isString()) {
              value = args[1].asString(rt).utf8(rt);
            }
            return jsi::Value(NucRnRuntime::setRootVar(varName, value));
          });
    }

    if (prop == "getVar") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          3,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 1 || !args[0].isString()) {
              return jsi::Value::undefined();
            }
            const std::string varName = args[0].asString(rt).utf8(rt);
            std::optional<facebook::react::SurfaceId> surfaceId;
            facebook::react::Tag tag = 0;

            if (count >= 2 && args[1].isNull()) {
              return jsi::Value::undefined();
            }
            if (count >= 2 && !args[1].isUndefined()) {
              if (args[1].isObject()) {
                jsi::Object wrapperObj = args[1].asObject(rt);
                if (wrapperObj.hasNativeState<facebook::react::ShadowNodeWrapper>(rt)) {
                  auto wrapper =
                      wrapperObj.getNativeState<facebook::react::ShadowNodeWrapper>(rt);
                  if (wrapper && wrapper->shadowNode) {
                    surfaceId = wrapper->shadowNode->getSurfaceId();
                    tag = wrapper->shadowNode->getTag();
                  } else {
                    return jsi::Value::undefined();
                  }
                } else {
                  return jsi::Value::undefined();
                }
              } else if (args[1].isNumber()) {
                tag = static_cast<facebook::react::Tag>(readSafeInt32(args[1], 0));
                if (tag <= 0) {
                  return jsi::Value::undefined();
                }
                if (count >= 3 && args[2].isNumber()) {
                  const int32_t sid = readSafeInt32(args[2], -1);
                  if (sid >= 0) {
                    surfaceId = static_cast<facebook::react::SurfaceId>(sid);
                  }
                }
              } else {
                return jsi::Value::undefined();
              }
            }

            const ComputedVarResult result =
                NucRnRegistry::instance().queryVar(surfaceId, tag, varName);
            if (std::holds_alternative<double>(result)) {
              return jsi::Value(std::get<double>(result));
            }
            if (std::holds_alternative<std::string>(result)) {
              return jsi::String::createFromUtf8(rt, std::get<std::string>(result));
            }
            return jsi::Value::undefined();
          });
    }

    if (prop == "setColorRoles") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          2,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 2 || !args[0].isBool() || !args[1].isObject()) {
              return jsi::Value(false);
            }
            const bool dark = args[0].getBool();
            jsi::Object obj = args[1].asObject(rt);
            std::array<uint32_t, NUC_RN_COLOR_ROLE_COUNT> roles{};

            if (obj.isArray(rt)) {
              jsi::Array arr = obj.asArray(rt);
              if (arr.size(rt) != NUC_RN_COLOR_ROLE_COUNT) {
                return jsi::Value(false);
              }
              for (size_t i = 0; i < NUC_RN_COLOR_ROLE_COUNT; ++i) {
                jsi::Value item = arr.getValueAtIndex(rt, i);
                if (!item.isNumber()) {
                  return jsi::Value(false);
                }
                const double v = item.asNumber();
                if (!std::isfinite(v) || v < -2147483648.0 || v > 4294967295.0) {
                  return jsi::Value(false);
                }
                roles[i] = static_cast<uint32_t>(static_cast<int64_t>(v));
              }
              return jsi::Value(NucRnRuntime::setColorRoles(dark, roles.data(), roles.size()));
            }

            if (obj.hasProperty(rt, "buffer")) {
              jsi::Value bufVal = obj.getProperty(rt, "buffer");
              if (bufVal.isObject() && bufVal.asObject(rt).isArrayBuffer(rt)) {
                jsi::ArrayBuffer ab = bufVal.asObject(rt).getArrayBuffer(rt);
                const size_t sz = ab.size(rt);
                size_t offset = 0;
                size_t byteLen = sz;
                bool valid = true;
                if (obj.hasProperty(rt, "BYTES_PER_ELEMENT")) {
                  jsi::Value bpeVal = obj.getProperty(rt, "BYTES_PER_ELEMENT");
                  if (!bpeVal.isNumber() || bpeVal.asNumber() != static_cast<double>(sizeof(uint32_t))) {
                    valid = false;
                  }
                }
                if (valid && obj.hasProperty(rt, "byteOffset")) {
                  valid = readSafeSizeT(obj.getProperty(rt, "byteOffset"), sz, offset);
                }
                if (valid && obj.hasProperty(rt, "byteLength")) {
                  valid = readSafeSizeT(obj.getProperty(rt, "byteLength"), sz, byteLen);
                }
                constexpr size_t kRequiredBytes = NUC_RN_COLOR_ROLE_COUNT * sizeof(uint32_t);
                if (valid && offset <= sz && byteLen == kRequiredBytes &&
                    byteLen <= sz - offset) {
                  std::memcpy(roles.data(), ab.data(rt) + offset, kRequiredBytes);
                  return jsi::Value(
                      NucRnRuntime::setColorRoles(dark, roles.data(), NUC_RN_COLOR_ROLE_COUNT));
                }
              }
            }
            return jsi::Value(false);
          });
    }

    if (prop == "setAccessibility") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          2,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            std::optional<bool> reducedMotion;
            std::optional<bool> highContrast;
            if (count >= 1 && args[0].isBool()) {
              reducedMotion = args[0].getBool();
            }
            if (count >= 2 && args[1].isBool()) {
              highContrast = args[1].getBool();
            }
            NucRnRuntime::setAccessibility(reducedMotion, highContrast);
            return jsi::Value::undefined();
          });
    }

    if (prop == "isDark") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          0,
          [](jsi::Runtime&, const jsi::Value&, const jsi::Value*, size_t) -> jsi::Value {
            return jsi::Value(NucRnRuntime::isDark());
          });
    }

    if (prop == "setValuesListenerActive") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          1,
          [](jsi::Runtime&, const jsi::Value&, const jsi::Value* args, size_t count) -> jsi::Value {
            if (count >= 1 && args[0].isBool()) {
              NucRnValues::instance().setListenerActive(args[0].getBool());
            }
            return jsi::Value::undefined();
          });
    }

    if (prop == "getValuesVersion") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          0,
          [](jsi::Runtime& rt, const jsi::Value&, const jsi::Value*, size_t) -> jsi::Value {
            const ValuesVersion ver = NucRnValues::instance().version();
            jsi::Object o(rt);
            o.setProperty(rt, "root", static_cast<double>(ver.root));
            o.setProperty(rt, "tree", static_cast<double>(ver.tree));
            return o;
          });
    }

    if (prop == "setNodeMotionEvents") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          4,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 4) {
              return jsi::Value::null();
            }
            const auto tag = static_cast<facebook::react::Tag>(readSafeInt32(args[0], 0));
            const auto surfaceId =
                static_cast<facebook::react::SurfaceId>(readSafeInt32(args[1], 0));

            std::shared_ptr<const facebook::react::ShadowNode> shadowNode;
            if (args[2].isObject()) {
              jsi::Object wrapperObj = args[2].asObject(rt);
              if (wrapperObj.hasNativeState<facebook::react::ShadowNodeWrapper>(rt)) {
                auto wrapper =
                    wrapperObj.getNativeState<facebook::react::ShadowNodeWrapper>(rt);
                if (wrapper && wrapper->shadowNode) {
                  shadowNode = wrapper->shadowNode;
                }
              }
            }

            const int32_t rawMask = readSafeInt32(args[3], 0);
            if (rawMask < 0) {
              const auto resolvedTag = shadowNode ? shadowNode->getTag() : tag;
              const auto resolvedSurface = shadowNode ? shadowNode->getSurfaceId() : surfaceId;
              if (resolvedTag <= 0) {
                return jsi::Value::null();
              }
              jsi::Object out(rt);
              out.setProperty(rt, "surfaceId", static_cast<double>(resolvedSurface));
              out.setProperty(rt, "tag", static_cast<double>(resolvedTag));
              return out;
            }
            const uint32_t eventMask = static_cast<uint32_t>(rawMask) & 0xFFu;
            auto resolved = NucRnMotion::instance().setNodeMotionEvents(
                tag, surfaceId, shadowNode, eventMask);
            if (!resolved.has_value()) {
              return jsi::Value::null();
            }
            jsi::Object out(rt);
            out.setProperty(rt, "surfaceId", static_cast<double>(resolved->first));
            out.setProperty(rt, "tag", static_cast<double>(resolved->second));
            return out;
          });
    }

    if (prop == "setMotionEventsListenerActive") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          1,
          [](jsi::Runtime&, const jsi::Value&, const jsi::Value* args, size_t count) -> jsi::Value {
            if (count >= 1 && args[0].isBool()) {
              NucRnMotion::instance().setListenerActive(args[0].getBool());
            }
            return jsi::Value::undefined();
          });
    }

    if (prop == "resetMotion") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          3,
          [installEventListener](
              jsi::Runtime& rt,
              const jsi::Value&,
              const jsi::Value* args,
              size_t count) -> jsi::Value {
            maybeLazyAttachUiManager(rt, installEventListener);
            if (count < 1 || args[0].isNull() || args[0].isUndefined()) {
              return jsi::Value(false);
            }
            facebook::react::Tag tag = 0;
            std::optional<facebook::react::SurfaceId> surfaceId;
            std::shared_ptr<const facebook::react::ShadowNode> shadowNode;
            bool subtree = false;

            if (args[0].isObject()) {
              jsi::Object wrapperObj = args[0].asObject(rt);
              if (wrapperObj.hasNativeState<facebook::react::ShadowNodeWrapper>(rt)) {
                auto wrapper =
                    wrapperObj.getNativeState<facebook::react::ShadowNodeWrapper>(rt);
                if (wrapper && wrapper->shadowNode) {
                  shadowNode = wrapper->shadowNode;
                } else {
                  return jsi::Value(false);
                }
              } else {
                return jsi::Value(false);
              }
            } else if (args[0].isNumber()) {
              tag = static_cast<facebook::react::Tag>(readSafeInt32(args[0], 0));
              if (tag <= 0) {
                return jsi::Value(false);
              }
            } else {
              return jsi::Value(false);
            }

            if (count >= 2) {
              if (args[1].isNumber()) {
                const int32_t sid = readSafeInt32(args[1], -1);
                if (sid >= 0) {
                  surfaceId = static_cast<facebook::react::SurfaceId>(sid);
                }
              } else if (args[1].isBool()) {
                subtree = args[1].getBool();
              }
            }
            if (count >= 3 && args[2].isBool()) {
              subtree = args[2].getBool();
            }

            return jsi::Value(
                NucRnMotion::instance().resetMotion(tag, surfaceId, shadowNode, subtree));
          });
    }

    if (prop == "getMotionMetrics") {
      return jsi::Function::createFromHostFunction(
          rt,
          name,
          0,
          [](jsi::Runtime& rt, const jsi::Value&, const jsi::Value*, size_t) -> jsi::Value {
            const auto m = NucRnMotion::instance().getMetrics();
            jsi::Object o(rt);
            o.setProperty(rt, "activeNodes", static_cast<double>(m.activeNodes));
            o.setProperty(rt, "wakeMode", static_cast<double>(m.wakeMode));
            o.setProperty(rt, "totalTicks", static_cast<double>(m.totalTicks));
            o.setProperty(rt, "visualFrames", static_cast<double>(m.visualFrames));
            o.setProperty(rt, "layoutFrames", static_cast<double>(m.layoutFrames));
            o.setProperty(rt, "finalSyncs", static_cast<double>(m.finalSyncs));
            o.setProperty(rt, "eventsDispatched", static_cast<double>(m.eventsDispatched));
            return o;
          });
    }

    return jsi::Value::undefined();
  }

 private:
#ifdef __ANDROID__
  uint64_t binding_{0};
#endif
  bool installFabricEventListener_;
};

} // namespace

void installNucRnJsiObject(jsi::Runtime& runtime, bool installFabricEventListener) {
  auto hostObj = std::make_shared<NucRnHostObject>(installFabricEventListener);
  runtime.global().setProperty(
      runtime,
      "__nucRn",
      jsi::Object::createFromHostObject(runtime, std::move(hostObj)));
  NucRnRuntime::logLine("[nucss-rn] global.__nucRn JSI HostObject installed");
}

} // namespace nucss::rnlite
