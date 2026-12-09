require "json"

package = JSON.parse(File.read(File.join(__dir__, "package.json")))

Pod::Spec.new do |s|
  s.name         = "NucssRnLite"
  s.version      = package["version"]
  s.summary      = package["description"]
  s.homepage     = package["homepage"]
  s.license      = package["license"]
  s.author       = package["author"]
  s.platforms    = { :ios => min_ios_version_supported }
  s.source       = { :git => "https://github.com/sakhnyuk/nucss.git", :tag => "#{s.version}" }

  s.source_files = "cpp/**/*.{h,cpp}", "ios/**/*.{h,m,mm}"
  s.public_header_files = "ios/NucRnLiteModule.h", "ios/NucRnPlatform.h"
  s.vendored_frameworks = "ios/NucssRnLite.xcframework"

  s.pod_target_xcconfig = {
    "CLANG_CXX_LANGUAGE_STANDARD" => "c++20",
    "HEADER_SEARCH_PATHS" => [
      "\"$(PODS_TARGET_SRCROOT)/cpp\"",
      "\"$(PODS_TARGET_SRCROOT)/ios\"",
      "\"$(PODS_ROOT)/Headers/Private/React-Core\"",
      "\"$(PODS_ROOT)/Headers/Public/React-Core\"",
      "\"$(PODS_ROOT)/Headers/Public/React-Fabric\"",
      "\"$(PODS_ROOT)/Headers/Public/React-RuntimeApple\"",
      "\"$(PODS_ROOT)/Headers/Public/React-RuntimeCore\"",
    ].join(" "),
    "DEFINES_MODULE" => "YES"
  }

  install_modules_dependencies(s)
end
