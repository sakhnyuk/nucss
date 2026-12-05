// Bridges the three parts of the NitroUI layout contract that bun:ffi cannot call directly:
// functions that return a struct by value (NLGetFrame, NLGetInsets) and a measure callback that
// returns NLSize by value. The shim resolves the provider's symbols from the provider dylib with
// dlopen/dlsym, so one shim serves every provider (Yoga, Starlight, a future Rust one).
#include <NitroLayout/Layout.h>
#include <dlfcn.h>
#include <stdint.h>
#include <stdlib.h>

typedef NLFrame (*GetFrameFn)(NLNodeRef);
typedef NLInsets (*GetInsetsFn)(NLNodeRef);
typedef void (*SetMeasureFn)(NLNodeRef, void*, NLMeasureCallback);

// The JS measure function writes the result into `out` (two floats) instead of returning a struct.
typedef void (*JSMeasureFn)(void* context, float width, int32_t widthMode, float height, int32_t heightMode, float* out);

static GetFrameFn getFrame;
static GetInsetsFn getInsets;
static SetMeasureFn setMeasure;
static JSMeasureFn jsMeasure;

// Returns 0 on success, or the index of the first symbol that could not be resolved (1-based).
int NLShimLoad(const char* providerPath, JSMeasureFn measure) {
  void* handle = dlopen(providerPath, RTLD_NOW | RTLD_LOCAL);
  if (!handle) return -1;
  getFrame = (GetFrameFn)dlsym(handle, "NLGetFrame");
  if (!getFrame) return 1;
  getInsets = (GetInsetsFn)dlsym(handle, "NLGetInsets");
  if (!getInsets) return 2;
  setMeasure = (SetMeasureFn)dlsym(handle, "NLSetMeasureCallback");
  if (!setMeasure) return 3;
  jsMeasure = measure;
  return 0;
}

void NLShimGetFrame(NLNodeRef node, float* out) {
  NLFrame f = getFrame(node);
  out[0] = f.x; out[1] = f.y; out[2] = f.width; out[3] = f.height;
}

void NLShimGetInsets(NLNodeRef node, float* out) {
  NLInsets i = getInsets(node);
  out[0] = i.top; out[1] = i.right; out[2] = i.bottom; out[3] = i.left;
}

static NLSize trampoline(void* context, float width, NLConstraintMode widthMode, float height, NLConstraintMode heightMode) {
  float out[2] = {0.f, 0.f};
  jsMeasure(context, width, (int32_t)widthMode, height, (int32_t)heightMode, out);
  NLSize size = {out[0], out[1]};
  return size;
}

// Installs (or, with enable == 0, removes) the measure callback on a node; context is passed through.
void NLShimSetMeasure(NLNodeRef node, void* context, int32_t enable) {
  setMeasure(node, context, enable ? trampoline : NULL);
}
