# Included by NitroUI's Android build after it made the package's static library NitroCss
# (nitro-ui-cli prepareAndroid.ts). The JNI functions Kotlin calls are found by the JVM by name, so
# nothing references them at link time: they go into NitroUI's runtime library itself, where they are
# always kept, instead of into NitroCss, whose unreferenced members the linker drops.
target_sources(NitroUIRuntime PRIVATE "${CMAKE_CURRENT_LIST_DIR}/jni/NucJni.cpp")
# The engine's header, from the layout provider (scripts/build-engine-android.sh).
target_link_libraries(NitroUIRuntime PRIVATE NitroLayoutProvider)
# The C++ object's header (NitroCss/HybridCssEngine.hpp), as Package.swift adds it on iOS.
target_include_directories(NitroCss PUBLIC "${CMAKE_CURRENT_LIST_DIR}/../cpp/include")
