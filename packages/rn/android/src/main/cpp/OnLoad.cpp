#include <fbjni/fbjni.h>

#include "NucRnAndroidRuntime.h"

JNIEXPORT jint JNICALL JNI_OnLoad(JavaVM* vm, void*) {
  return facebook::jni::initialize(vm, [] {
    nucss::rn::android::NucRnAndroidRuntime::registerNatives();
    nucss::rn::android::ensureCssViewComponentDescriptorRegistered();
    nucss::rn::android::ensureAndroidDispatchMainRegistered();
  });
}
