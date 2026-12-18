# Included by NitroUI's Android build after it made the package's static library NitroCss
# (nitro-ui-cli prepareAndroid.ts). The JNI functions Kotlin calls are found by the JVM by name, so
# nothing references them at link time: they go into NitroUI's runtime library itself, where they are
# always kept, instead of into NitroCss, whose unreferenced members the linker drops.
target_sources(NitroUIRuntime PRIVATE "${CMAKE_CURRENT_LIST_DIR}/jni/NucJni.cpp")
# The components call the engine's own functions, so the app's layout provider must be nucss's: NitroUI's build has
# added the provider `layoutEngine` names in app.json (as of the last `nitro-ui prepare`) before it includes this
# file, and nucss's provider is the target NitroLayoutCss (its CMakeLists.txt). Without this check the build stops
# at a header that is not found.
if(NOT TARGET NitroLayoutCss)
  message(FATAL_ERROR "@nucss/nitro-ui needs its own layout engine, and the app is built with another (${NITRO_UI_LAYOUT_PROVIDER}). "
    "Set \"layoutEngine\": \"@nucss/nitro-ui/layout\" in app.json, then run `nitro-ui prepare` and build the app again.")
endif()
# The engine's header, from the layout provider (scripts/build-engine-android.sh).
target_link_libraries(NitroUIRuntime PRIVATE NitroLayoutProvider)
# The C++ object's header (NitroCss/HybridCssEngine.hpp), as Package.swift adds it on iOS.
target_include_directories(NitroCss PUBLIC "${CMAKE_CURRENT_LIST_DIR}/../cpp/include")
