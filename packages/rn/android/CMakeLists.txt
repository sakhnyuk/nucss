cmake_minimum_required(VERSION 3.18)
project(nucss_rn_fabric LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

if(NOT DEFINED PACKAGE_ROOT)
  set(PACKAGE_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/..")
endif()

if(NOT DEFINED CODEGEN_JNI_DIR)
  set(CODEGEN_JNI_DIR "${CMAKE_CURRENT_SOURCE_DIR}/build/generated/source/codegen/jni")
endif()

include("${REACT_NATIVE_DIR}/ReactAndroid/cmake-utils/folly-flags.cmake")

find_package(ReactAndroid REQUIRED CONFIG)
find_package(fbjni REQUIRED CONFIG)

add_library(nucss_rn STATIC IMPORTED)
set_target_properties(nucss_rn PROPERTIES
  IMPORTED_LOCATION "${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/${ANDROID_ABI}/libnucss_rn.a"
  INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/include"
)

set(NUC_RN_SPEC_COMPONENTS_DIR "${CODEGEN_JNI_DIR}/react/renderer/components/NucRnSpec")
set(NUC_RN_SPEC_SRCS "")
if(EXISTS "${NUC_RN_SPEC_COMPONENTS_DIR}/Props.cpp")
  list(APPEND NUC_RN_SPEC_SRCS "${NUC_RN_SPEC_COMPONENTS_DIR}/Props.cpp")
endif()
if(EXISTS "${NUC_RN_SPEC_COMPONENTS_DIR}/EventEmitters.cpp")
  list(APPEND NUC_RN_SPEC_SRCS "${NUC_RN_SPEC_COMPONENTS_DIR}/EventEmitters.cpp")
endif()

add_library(nucss_rn_fabric SHARED
  "${PACKAGE_ROOT}/cpp/CssViewShadowNode.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnCommitHook.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnEventListener.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnJsi.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnMotion.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnPropsFastPath.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnRegistry.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnRuntime.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnTargetRegistry.cpp"
  "${PACKAGE_ROOT}/cpp/NucRnValues.cpp"
  ${NUC_RN_SPEC_SRCS}
  "${CMAKE_CURRENT_SOURCE_DIR}/src/main/cpp/NucRnAndroidRuntime.cpp"
  "${CMAKE_CURRENT_SOURCE_DIR}/src/main/cpp/OnLoad.cpp"
)

target_include_directories(nucss_rn_fabric PRIVATE
  "${PACKAGE_ROOT}/cpp"
  "${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/include"
  "${CMAKE_CURRENT_SOURCE_DIR}/src/main/cpp"
  "${CODEGEN_JNI_DIR}"
)

# RN 0.82–0.86 Android prefab places HostPlatformParagraphProps.h under
# .../react/renderer/components/text/platform/android without adding that
# subdirectory to ReactAndroid::reactnative's INTERFACE_INCLUDE_DIRECTORIES.
get_target_property(RN_INCLUDE_DIRS ReactAndroid::reactnative INTERFACE_INCLUDE_DIRECTORIES)
if(RN_INCLUDE_DIRS)
  foreach(inc_dir IN LISTS RN_INCLUDE_DIRS)
    set(RN_ANDROID_TEXT_INC "${inc_dir}/react/renderer/components/text/platform/android")
    if(EXISTS "${RN_ANDROID_TEXT_INC}/react/renderer/components/text/HostPlatformParagraphProps.h")
      target_include_directories(nucss_rn_fabric PRIVATE "${RN_ANDROID_TEXT_INC}")
    endif()
  endforeach()
endif()

target_compile_options(nucss_rn_fabric PRIVATE
  ${folly_FLAGS}
  -fexceptions
  -frtti
  -std=c++20
  -Wall
  -Wno-deprecated-declarations
  -ffunction-sections
  -fdata-sections
)

target_compile_definitions(nucss_rn_fabric PRIVATE
  NUC_RN_FULL=1
  RN_SERIALIZABLE_STATE
  RN_ALLOW_FRAMEWORKS
)

target_link_options(nucss_rn_fabric PRIVATE
  -Wl,--gc-sections
  # NDK 27 and older align to 4 KB. Android 15+ devices can use 16 KB pages.
  -Wl,-z,max-page-size=16384
)

target_link_libraries(nucss_rn_fabric PRIVATE
  nucss_rn
  ReactAndroid::reactnative
  ReactAndroid::jsi
  fbjni::fbjni
  android
  log
  dl
  m
)
