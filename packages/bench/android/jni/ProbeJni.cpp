// The JNI side of com.margelo.nitro.cssbench.ProbeNative: the engine's trace in an engine built with its `trace`
// feature. Compiled into NitroUI's runtime library itself (android/nitro-ui.cmake), as nucss's NucJni.cpp
// is: the JVM finds these functions by name, nothing references them at link time.
//
// The engine's trace functions are declared weak: an engine built for users doesn't have them, and then they are
// null here (the engine is linked statically into the same library, so no dlsym is needed).

#include <jni.h>

#include <android/trace.h>

#include <cstdint>
#include <string>
#include <vector>

extern "C" {
using NucTraceHook = void (*)(uint8_t phase, const char* name);
void nuc_trace_set_hooks(NucTraceHook begin, NucTraceHook end) __attribute__((weak));
char* nuc_trace_take_json() __attribute__((weak));
void nuc_trace_free(char* s) __attribute__((weak));
// A node's own measure function under given constraints (docs/internals/TAFFY-PERF.md, the text rule's canary).
bool nuc_node_measure(void* node, float width, int32_t width_mode, float height, int32_t height_mode, float* out_width,
                      float* out_height) __attribute__((weak));
}

namespace {

// Whether each open phase opened a section: tracing may start or stop between a phase's begin and end. The engine
// calls the hooks on the thread that registered them (the UI thread).
thread_local std::vector<bool> opened;

// A stage-wide phase of the engine as a trace section; sections nest.
void began(uint8_t, const char* name) {
  const bool on = ATrace_isEnabled();
  opened.push_back(on);
  if (!on) return;
  std::string section = "nucss engine ";
  section += name != nullptr ? name : "?";
  ATrace_beginSection(section.c_str());
}

void ended(uint8_t, const char*) {
  if (opened.empty()) return;
  const bool on = opened.back();
  opened.pop_back();
  if (on) ATrace_endSection();
}

} // namespace

extern "C" {

JNIEXPORT void JNICALL Java_com_margelo_nitro_cssbench_ProbeNative_installHooksNative(JNIEnv*, jclass) {
  if (nuc_trace_set_hooks != nullptr) nuc_trace_set_hooks(began, ended);
}

JNIEXPORT jstring JNICALL Java_com_margelo_nitro_cssbench_ProbeNative_takeTrace(JNIEnv* e, jclass) {
  if (nuc_trace_take_json == nullptr || nuc_trace_free == nullptr) return nullptr;
  char* json = nuc_trace_take_json();
  if (json == nullptr) return nullptr;
  jstring out = e->NewStringUTF(json);
  nuc_trace_free(json);
  return out;
}

JNIEXPORT jfloatArray JNICALL Java_com_margelo_nitro_cssbench_ProbeNative_measure(JNIEnv* e, jclass, jlong node, jfloat width,
                                                                                 jint widthMode, jfloat height,
                                                                                 jint heightMode) {
  float w = 0;
  float h = 0;
  if (nuc_node_measure == nullptr || node == 0 ||
      !nuc_node_measure(reinterpret_cast<void*>(node), width, widthMode, height, heightMode, &w, &h)) {
    return e->NewFloatArray(0);
  }
  jfloatArray out = e->NewFloatArray(2);
  const jfloat values[2] = {w, h};
  e->SetFloatArrayRegion(out, 0, 2, values);
  return out;
}

} // extern "C"
