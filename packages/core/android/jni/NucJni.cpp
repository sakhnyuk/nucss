// The JNI side of com.margelo.nitro.css.NucNative: Kotlin's calls into the engine and the engine's
// calls back into Kotlin (min-content widths, the painter, the animator). Compiled into NitroUI's runtime library
// itself (android/nitro-ui.cmake), not into the package's static library: nothing references these
// functions at link time (the JVM finds them by name), so an archive member would be dropped.
//
// Every call happens on the main thread, which the JVM knows (NitroUI's UI thread).

#include <jni.h>

#include <cstddef>
#include <cstdint>
#include <cstring>
#include <ctime>
#include <limits>
#include <vector>

#include <nucss_engine.h>

namespace {

JavaVM* vm = nullptr;
jclass nativeClass = nullptr;
jmethodID minContentMethod = nullptr;
jmethodID paintMethod = nullptr;
jmethodID paintBatchMethod = nullptr;
jmethodID resizedMethod = nullptr;
jmethodID textChangedMethod = nullptr;
jmethodID motionMethod = nullptr;
jmethodID scheduleMethod = nullptr;
jmethodID resolveColorMethod = nullptr;
jmethodID trackStatesMethod = nullptr;

JNIEnv* env() {
  JNIEnv* e = nullptr;
  if (vm == nullptr || vm->GetEnv(reinterpret_cast<void**>(&e), JNI_VERSION_1_6) != JNI_OK) return nullptr;
  return e;
}

// A Kotlin exception must not cross into the engine: it is described in the log and cleared.
bool cleared(JNIEnv* e) {
  if (!e->ExceptionCheck()) return true;
  e->ExceptionDescribe();
  e->ExceptionClear();
  return false;
}

NLNode* nodeAt(jlong node) {
  return reinterpret_cast<NLNode*>(static_cast<uintptr_t>(node));
}

float minContent(void* context) {
  JNIEnv* e = env();
  if (e == nullptr) return 0;
  const auto node = static_cast<jlong>(reinterpret_cast<uintptr_t>(context));
  const jfloat width = e->CallStaticFloatMethod(nativeClass, minContentMethod, node);
  return cleared(e) ? width : 0;
}

jlong handle(NLNode* node) {
  return static_cast<jlong>(reinterpret_cast<uintptr_t>(node));
}

// The painter, addressed by node (nuc_set_node_painter): Kotlin finds the view (NodeViews) and says
// whether it did. The records are lent for the call only, as a direct buffer over the engine's bytes.
bool paint(NLNode* node, const uint8_t* records, size_t length) {
  JNIEnv* e = env();
  if (e == nullptr) return false;
  jobject buffer = e->NewDirectByteBuffer(const_cast<uint8_t*>(records), static_cast<jlong>(length));
  if (buffer == nullptr) {
    cleared(e);
    return false;
  }
  const jboolean found = e->CallStaticBooleanMethod(nativeClass, paintMethod, handle(node), buffer);
  e->DeleteLocalRef(buffer);
  // A Kotlin exception while painting: the records are taken (not retried forever), the error logged.
  return cleared(e) ? found == JNI_TRUE : true;
}

void resized(NLNode* node) {
  JNIEnv* e = env();
  if (e == nullptr) return;
  e->CallStaticVoidMethod(nativeClass, resizedMethod, handle(node));
  cleared(e);
}

struct BatchBuffer {
  std::vector<uint8_t> bytes;
  jobject directBuf = nullptr;
  uint8_t* directPtr = nullptr;
  size_t directCap = 0;
  bool inUse = false;
};

BatchBuffer pooledBatch;

void appendU64LE(std::vector<uint8_t>& out, uint64_t v) {
  for (int i = 0; i < 8; i++) out.push_back(static_cast<uint8_t>((v >> (i * 8)) & 0xFFu));
}

void appendU32LE(std::vector<uint8_t>& out, uint32_t v) {
  for (int i = 0; i < 4; i++) out.push_back(static_cast<uint8_t>((v >> (i * 8)) & 0xFFu));
}

size_t markAllPaintMissed(const NUCPaintItem* items, size_t count, uint32_t* outMissed, size_t missedCap) {
  size_t missed = 0;
  for (size_t i = 0; i < count && missed < missedCap; i++) {
    if (items[i].length > 0) outMissed[missed++] = static_cast<uint32_t>(i);
  }
  return missed;
}

// Batched painter addressed by node (nuc_set_node_paint_batch): packs `[node:u64 LE][len:u32 LE][payload]`
// into a reusable direct buffer and crosses JNI once for the whole batch. Re-entrant calls allocate
// a temporary buffer so nested deliveries never alias the pooled one.
size_t paintBatch(const NUCPaintItem* items, size_t count, uint32_t* outMissed, size_t missedCap) {
  if (items == nullptr || count == 0) return 0;
  JNIEnv* e = env();
  if (e == nullptr) return markAllPaintMissed(items, count, outMissed, missedCap);

  size_t totalBytes = 0;
  for (size_t i = 0; i < count; i++) {
    if (items[i].length > static_cast<size_t>(std::numeric_limits<int32_t>::max()) ||
        totalBytes > static_cast<size_t>(std::numeric_limits<int32_t>::max()) - 12 - items[i].length) {
      // Fallback per-node if a pathological batch exceeds 32-bit ByteBuffer capacity.
      size_t missed = 0;
      for (size_t j = 0; j < count; j++) {
        auto* n = static_cast<NLNode*>(items[j].target);
        if (items[j].length == 0) {
          resized(n);
        } else if (!paint(n, items[j].records, items[j].length) && missed < missedCap) {
          outMissed[missed++] = static_cast<uint32_t>(j);
        }
      }
      return missed;
    }
    totalBytes += 12 + items[i].length;
  }

  auto packInto = [&](std::vector<uint8_t>& buf) {
    buf.clear();
    buf.reserve(totalBytes);
    for (size_t i = 0; i < count; i++) {
      appendU64LE(buf, static_cast<uint64_t>(reinterpret_cast<uintptr_t>(items[i].target)));
      appendU32LE(buf, static_cast<uint32_t>(items[i].length));
      if (items[i].length > 0 && items[i].records != nullptr) {
        const size_t offset = buf.size();
        buf.resize(offset + items[i].length);
        std::memcpy(buf.data() + offset, items[i].records, items[i].length);
      }
    }
  };

  jobject buffer = nullptr;
  bool deleteLocalBuffer = false;
  bool usingPooled = false;
  std::vector<uint8_t> tempBytes;

  if (!pooledBatch.inUse) {
    pooledBatch.inUse = true;
    usingPooled = true;
    packInto(pooledBatch.bytes);
    if (pooledBatch.directBuf == nullptr || pooledBatch.directPtr != pooledBatch.bytes.data() ||
        pooledBatch.directCap < pooledBatch.bytes.capacity()) {
      if (pooledBatch.directBuf != nullptr) {
        e->DeleteGlobalRef(pooledBatch.directBuf);
        pooledBatch.directBuf = nullptr;
        pooledBatch.directPtr = nullptr;
        pooledBatch.directCap = 0;
      }
      jobject local = e->NewDirectByteBuffer(pooledBatch.bytes.data(), static_cast<jlong>(pooledBatch.bytes.capacity()));
      if (local == nullptr) {
        cleared(e);
        pooledBatch.inUse = false;
        return markAllPaintMissed(items, count, outMissed, missedCap);
      }
      pooledBatch.directBuf = e->NewGlobalRef(local);
      e->DeleteLocalRef(local);
      if (pooledBatch.directBuf == nullptr) {
        cleared(e);
        pooledBatch.inUse = false;
        return markAllPaintMissed(items, count, outMissed, missedCap);
      }
      pooledBatch.directPtr = pooledBatch.bytes.data();
      pooledBatch.directCap = pooledBatch.bytes.capacity();
    }
    buffer = pooledBatch.directBuf;
  } else {
    packInto(tempBytes);
    buffer = e->NewDirectByteBuffer(tempBytes.data(), static_cast<jlong>(tempBytes.size()));
    if (buffer == nullptr) {
      cleared(e);
      return markAllPaintMissed(items, count, outMissed, missedCap);
    }
    deleteLocalBuffer = true;
  }

  auto* missedArr = static_cast<jintArray>(e->CallStaticObjectMethod(
      nativeClass, paintBatchMethod, buffer, static_cast<jint>(totalBytes), static_cast<jint>(count)));
  if (deleteLocalBuffer) e->DeleteLocalRef(buffer);
  if (usingPooled) pooledBatch.inUse = false;

  if (!cleared(e)) {
    if (missedArr != nullptr) e->DeleteLocalRef(missedArr);
    return 0;
  }
  if (missedArr == nullptr) return 0;

  const jsize missedLen = e->GetArrayLength(missedArr);
  const size_t copyCount = static_cast<size_t>(missedLen) < missedCap ? static_cast<size_t>(missedLen) : missedCap;
  if (copyCount > 0) {
    // Copy into temporary jint buffer and widen to uint32_t.
    std::vector<jint> indices(copyCount);
    e->GetIntArrayRegion(missedArr, 0, static_cast<jsize>(copyCount), indices.data());
    if (cleared(e)) {
      for (size_t i = 0; i < copyCount; i++) outMissed[i] = static_cast<uint32_t>(indices[i]);
    } else {
      e->DeleteLocalRef(missedArr);
      return markAllPaintMissed(items, count, outMissed, missedCap);
    }
  }
  e->DeleteLocalRef(missedArr);
  return copyCount;
}

void textChanged(NLNode* node) {
  JNIEnv* e = env();
  if (e == nullptr) return;
  e->CallStaticVoidMethod(nativeClass, textChangedMethod, handle(node));
  cleared(e);
}

// The animator's clock: seconds of CLOCK_MONOTONIC, the time base of System.nanoTime() and of the
// Choreographer's frame times, which Kotlin passes to nuc_motion_tick. Read here: no call into Java.
double now() {
  timespec t{};
  clock_gettime(CLOCK_MONOTONIC, &t);
  return static_cast<double>(t.tv_sec) + static_cast<double>(t.tv_nsec) * 1e-9;
}

// A node's motion records, immediately before the paint batch they belong to (nuc_set_node_animator):
// lent for the call only, as the paint records are. False: Kotlin has no view for the node yet, and
// the engine keeps the records with their paint.
bool motion(NLNode* node, const uint8_t* records, size_t length) {
  JNIEnv* e = env();
  if (e == nullptr) return false;
  jobject buffer = e->NewDirectByteBuffer(const_cast<uint8_t*>(records), static_cast<jlong>(length));
  if (buffer == nullptr) {
    cleared(e);
    return false;
  }
  const jboolean found = e->CallStaticBooleanMethod(nativeClass, motionMethod, handle(node), buffer);
  e->DeleteLocalRef(buffer);
  // A Kotlin exception: the records are taken (not retried forever), the error logged; the paint
  // that follows shows the end values.
  return cleared(e) ? found == JNI_TRUE : true;
}

// The engine wants nuc_motion_tick: mode 0 no longer, 1 every display frame, 2 once in `delay` s.
void schedule(uint8_t mode, double delay) {
  JNIEnv* e = env();
  if (e == nullptr) return;
  e->CallStaticVoidMethod(nativeClass, scheduleMethod, static_cast<jint>(mode), static_cast<jdouble>(delay));
  cleared(e);
}

// The values JS reads (nuc_set_color_resolver): a role resolved by Kotlin (Colors) in the scheme `dark`, as
// 0xRRGGBBAA. The value is lent for the call only.
uint32_t resolveColor(const uint8_t* value, size_t length, bool dark) {
  JNIEnv* e = env();
  if (e == nullptr) return 0;
  jobject buffer = e->NewDirectByteBuffer(const_cast<uint8_t*>(value), static_cast<jlong>(length));
  if (buffer == nullptr) {
    cleared(e);
    return 0;
  }
  const jint rgba = e->CallStaticIntMethod(nativeClass, resolveColorMethod, buffer, dark ? JNI_TRUE : JNI_FALSE);
  e->DeleteLocalRef(buffer);
  return cleared(e) ? static_cast<uint32_t>(rgba) : 0;
}

// The host's state tracker addressed by node (nuc_set_node_state_tracker): Kotlin finds the view
// (NodeViews) and attaches :active / :hover observers; false keeps the node queued until attached.
bool trackStates(NLNode* node, uint8_t states) {
  JNIEnv* e = env();
  if (e == nullptr) return false;
  const jboolean found =
      e->CallStaticBooleanMethod(nativeClass, trackStatesMethod, handle(node), static_cast<jint>(states));
  return cleared(e) ? found == JNI_TRUE : true;
}

} // namespace

extern "C" {

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_installNative(JNIEnv* e, jclass cls) {
  e->GetJavaVM(&vm);
  nativeClass = static_cast<jclass>(e->NewGlobalRef(cls));
  minContentMethod = e->GetStaticMethodID(nativeClass, "minContent", "(J)F");
  paintMethod = e->GetStaticMethodID(nativeClass, "paint", "(JLjava/nio/ByteBuffer;)Z");
  paintBatchMethod = e->GetStaticMethodID(nativeClass, "paintBatch", "(Ljava/nio/ByteBuffer;II)[I");
  resizedMethod = e->GetStaticMethodID(nativeClass, "resized", "(J)V");
  textChangedMethod = e->GetStaticMethodID(nativeClass, "textChanged", "(J)V");
  motionMethod = e->GetStaticMethodID(nativeClass, "motion", "(JLjava/nio/ByteBuffer;)Z");
  scheduleMethod = e->GetStaticMethodID(nativeClass, "schedule", "(ID)V");
  nuc_set_node_painter(paint, resized, textChanged);
  nuc_set_node_paint_batch(paintBatch);
  // Motion events go to the package's JS layer (nuc_set_motion_listener, cpp/HybridCssEngine.cpp).
  nuc_set_node_animator(now, motion, schedule, nullptr);
  resolveColorMethod = e->GetStaticMethodID(nativeClass, "resolveColor", "(Ljava/nio/ByteBuffer;Z)I");
  nuc_set_color_resolver(resolveColor);
  trackStatesMethod = e->GetStaticMethodID(nativeClass, "trackStates", "(JI)Z");
  nuc_set_node_state_tracker(trackStates);
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_valuesChanged(JNIEnv*, jclass) {
  nuc_values_changed();
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_deliverHeld(JNIEnv*, jclass) {
  nuc_deliver_held();
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_fontsChanged(JNIEnv*, jclass) {
  nuc_fonts_changed();
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_motionTick(JNIEnv*, jclass, jdouble time) {
  nuc_motion_tick(time);
}

JNIEXPORT jdouble JNICALL Java_com_margelo_nitro_css_NucNative_motionNow(JNIEnv*, jclass) {
  return now();
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_setReducedMotion(JNIEnv*, jclass, jboolean reduce) {
  nuc_set_reduced_motion(reduce == JNI_TRUE);
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_setNodeState(JNIEnv*, jclass, jlong node, jint bit,
                                                                         jboolean on) {
  nuc_node_set_state(nodeAt(node), static_cast<uint8_t>(bit), on == JNI_TRUE);
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_setWindow(JNIEnv*, jclass, jfloat width, jfloat height,
                                                                      jfloat textScale, jfloat top, jfloat right,
                                                                      jfloat bottom, jfloat left) {
  nuc_set_window(width, height, textScale, top, right, bottom, left);
}

// The context is the node itself: Kotlin finds the node's text view (NodeViews), so no reference to
// a Java object is kept here and none can outlive its node.
JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_trackMinContent(JNIEnv*, jclass, jlong node) {
  nuc_node_set_min_content(nodeAt(node), reinterpret_cast<void*>(static_cast<uintptr_t>(node)), minContent);
}

JNIEXPORT jint JNICALL Java_com_margelo_nitro_css_NucNative_initElement(JNIEnv*, jclass, jlong node, jint element) {
  NLNode* n = nodeAt(node);
  nuc_node_set_element(n, static_cast<uint16_t>(element));
  return static_cast<jint>(nuc_node_states(n));
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_initText(JNIEnv*, jclass, jlong node) {
  NLNode* n = nodeAt(node);
  nuc_node_set_element(n, NUCElementText);
  nuc_node_set_min_content(n, reinterpret_cast<void*>(static_cast<uintptr_t>(node)), minContent);
}

JNIEXPORT jboolean JNICALL Java_com_margelo_nitro_css_NucNative_textTouch(JNIEnv*, jclass, jlong node, jint offset,
                                                                          jint phase) {
  return nuc_text_touch(nodeAt(node), static_cast<int32_t>(offset), static_cast<uint8_t>(phase)) ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT void JNICALL Java_com_margelo_nitro_css_NucNative_setTextPieces(JNIEnv* env, jclass, jlong node,
                                                                          jintArray starts, jintArray ends,
                                                                          jlongArray runs) {
  const jsize count = env->GetArrayLength(starts);
  std::vector<NUCPiece> pieces(static_cast<size_t>(count));
  jint* s = env->GetIntArrayElements(starts, nullptr);
  jint* e = env->GetIntArrayElements(ends, nullptr);
  jlong* r = env->GetLongArrayElements(runs, nullptr);
  for (jsize i = 0; i < count; i++) {
    pieces[static_cast<size_t>(i)] = NUCPiece{static_cast<uint32_t>(s[i]), static_cast<uint32_t>(e[i]), nodeAt(r[i])};
  }
  env->ReleaseIntArrayElements(starts, s, JNI_ABORT);
  env->ReleaseIntArrayElements(ends, e, JNI_ABORT);
  env->ReleaseLongArrayElements(runs, r, JNI_ABORT);
  nuc_text_set_pieces(nodeAt(node), pieces.data(), pieces.size());
}

} // extern "C"
