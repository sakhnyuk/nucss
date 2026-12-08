// The JNI side of com.margelo.nitro.css.NucNative: Kotlin's calls into the engine and the engine's
// calls back into Kotlin (min-content widths, the painter, the animator). Compiled into NitroUI's runtime library
// itself (android/nitro-ui.cmake), not into the package's static library: nothing references these
// functions at link time (the JVM finds them by name), so an archive member would be dropped.
//
// Every call happens on the main thread, which the JVM knows (NitroUI's UI thread).

#include <jni.h>

#include <cstddef>
#include <cstdint>
#include <ctime>
#include <vector>

#include <nucss_engine.h>

namespace {

JavaVM* vm = nullptr;
jclass nativeClass = nullptr;
jmethodID minContentMethod = nullptr;
jmethodID paintMethod = nullptr;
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
  resizedMethod = e->GetStaticMethodID(nativeClass, "resized", "(J)V");
  textChangedMethod = e->GetStaticMethodID(nativeClass, "textChanged", "(J)V");
  motionMethod = e->GetStaticMethodID(nativeClass, "motion", "(JLjava/nio/ByteBuffer;)Z");
  scheduleMethod = e->GetStaticMethodID(nativeClass, "schedule", "(ID)V");
  nuc_set_node_painter(paint, resized, textChanged);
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
