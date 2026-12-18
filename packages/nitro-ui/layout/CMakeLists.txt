# The Android build of the provider. NitroUI's runtime adds this directory with add_subdirectory (the app's
# `layoutEngine`) and links the target NitroLayoutProvider into its shared library, as it does for Yoga.
#
# The provider is the Rust engine, prebuilt per ABI into android/<abi>/ (arm64-v8a and x86_64 in the published
# package): app authors need no Rust toolchain.
cmake_minimum_required(VERSION 3.22.1)
project(NitroLayoutCss LANGUAGES C)

set(NUC_ENGINE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/android")
set(NUC_ENGINE_ARCHIVE "${NUC_ENGINE_DIR}/${ANDROID_ABI}/libnucss_engine.a")
if(NOT EXISTS "${NUC_ENGINE_ARCHIVE}")
  file(GLOB NUC_ENGINE_ABIS RELATIVE "${NUC_ENGINE_DIR}" "${NUC_ENGINE_DIR}/*/libnucss_engine.a")
  list(TRANSFORM NUC_ENGINE_ABIS REPLACE "/libnucss_engine.a$" "")
  list(JOIN NUC_ENGINE_ABIS "," NUC_ENGINE_ABI_LIST)
  message(FATAL_ERROR "The CSS layout engine has no prebuilt library for ${ANDROID_ABI} (it has: ${NUC_ENGINE_ABI_LIST}). "
    "Build the app for those: nitro-ui android --abi <one of them>, or -PnitroUIAbis=${NUC_ENGINE_ABI_LIST} for Gradle. "
    "In the package's own repository, scripts/build-engine-android.sh builds more (ABIS=\"${ANDROID_ABI}\").")
endif()

add_library(NucssEngine STATIC IMPORTED)
set_target_properties(NucssEngine PROPERTIES
  IMPORTED_LOCATION "${NUC_ENGINE_ARCHIVE}"
  INTERFACE_INCLUDE_DIRECTORIES "${NUC_ENGINE_DIR}/include")

# Every function of the contract is defined by the engine archive, except NLNodeFromHandle and NLNullNode, which
# NitroUI's NitroLayout library defines. CMake needs a source for the library: Sources/Provider.c, as on iOS.
add_library(NitroLayoutCss STATIC Sources/Provider.c)
add_library(NitroLayoutProvider ALIAS NitroLayoutCss)
target_include_directories(NitroLayoutCss PUBLIC include)
# Rust's standard library for Android needs libdl, libm and liblog of the NDK.
target_link_libraries(NitroLayoutCss PUBLIC NitroLayout NucssEngine dl m log)
