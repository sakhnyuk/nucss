# Included by NitroUI's Android build after it made the package's static library NitroCssBench (nitro-ui-cli
# prepareAndroid.ts). The JNI functions go into NitroUI's runtime library itself, as nucss's do
# (packages/nitro-ui/android/nitro-ui.cmake): the JVM finds them by name, so a static archive member would be
# dropped. ATrace_* come from libandroid.
target_sources(NitroUIRuntime PRIVATE "${CMAKE_CURRENT_LIST_DIR}/jni/ProbeJni.cpp")
target_link_libraries(NitroUIRuntime PRIVATE android)
