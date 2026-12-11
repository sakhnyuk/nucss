require "json"

package = JSON.parse(File.read(File.join(__dir__, "package.json")))
ios_min = [Gem::Version.new(min_ios_version_supported.to_s), Gem::Version.new("16.0")].max.to_s

Pod::Spec.new do |s|
  s.name         = "NucssRn"
  s.version      = package["version"]
  s.summary      = package["description"]
  s.homepage     = package["homepage"]
  s.license      = package["license"]
  s.author       = package["author"]
  s.platforms    = { :ios => ios_min }
  s.source       = { :git => "https://github.com/sakhnyuk/nucss.git", :tag => "#{s.version}" }

  s.source_files = "cpp/*.{h,cpp}", "ios/**/*.{h,m,mm,swift}"
  # Expose only pure Objective-C headers in the Clang module umbrella (DEFINES_MODULE=YES)
  # so Swift imports never parse C++-only Fabric/TurboModule headers.
  s.public_header_files = "ios/NucRnPlatform.h", "ios/NucRnColorRoles.h"
  s.vendored_frameworks = "ios/NucssRn.xcframework"
  s.frameworks   = "UIKit", "QuartzCore", "CoreGraphics", "CoreText", "Foundation"
  s.swift_version = "5.9"

  s.pod_target_xcconfig = {
    "CLANG_CXX_LANGUAGE_STANDARD" => "c++20",
    "GCC_PREPROCESSOR_DEFINITIONS" => "$(inherited) NUC_RN_FULL=1",
    "SWIFT_VERSION" => "5.9",
    "OTHER_SWIFT_FLAGS" => "$(inherited) -strict-concurrency=minimal -enable-upcoming-feature InternalImportsByDefault -enable-upcoming-feature MemberImportVisibility",
    "HEADER_SEARCH_PATHS" => [
      "\"$(PODS_TARGET_SRCROOT)/cpp\"",
      "\"$(PODS_TARGET_SRCROOT)/ios\"",
      "\"$(PODS_ROOT)/Headers/Private/React-Core\"",
      "\"$(PODS_ROOT)/Headers/Public/React-Core\"",
      "\"$(PODS_ROOT)/Headers/Public/React-Fabric\"",
      "\"$(PODS_ROOT)/Headers/Public/React-FabricComponents\"",
      "\"$(PODS_ROOT)/Headers/Public/React-RuntimeApple\"",
      "\"$(PODS_ROOT)/Headers/Public/React-RuntimeCore\"",
      "\"$(PODS_ROOT)/Headers/Private/Yoga\"",
    ].join(" "),
    "DEFINES_MODULE" => "YES"
  }

  install_modules_dependencies(s)
end
