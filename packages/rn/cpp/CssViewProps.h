#pragma once

#include <react/renderer/components/view/ViewEventEmitter.h>
#include <react/renderer/components/view/ViewProps.h>
#include <react/renderer/core/PropsParserContext.h>
#include <react/renderer/core/RawProps.h>

#if __has_include(<react/renderer/components/NucRnSpec/Props.h>) && \
    __has_include(<react/renderer/components/NucRnSpec/EventEmitters.h>)
#include <react/renderer/components/NucRnSpec/EventEmitters.h>
#include <react/renderer/components/NucRnSpec/Props.h>
#elif defined(NUC_RN_STANDALONE_SYNTAX_CHECK)
// Standalone fallback for offline `-fsyntax-only` and unit-test builds when React Native codegen
// headers (`NucRnSpec`) are not generated yet. Guarded behind `NUC_RN_STANDALONE_SYNTAX_CHECK` so
// CocoaPods / Gradle builds fail loudly instead of risking an ODR mismatch with codegen types.
namespace facebook::react {

class NucCssViewProps final : public ViewProps {
 public:
  NucCssViewProps() = default;
  NucCssViewProps(
      const PropsParserContext& context,
      const NucCssViewProps& sourceProps,
      const RawProps& rawProps)
      : ViewProps(context, sourceProps, rawProps) {}

#ifdef RN_SERIALIZABLE_STATE
  ComponentName getDiffPropsImplementationTarget() const override {
    return "NucCssView";
  }

  folly::dynamic getDiffProps(const Props* prevProps) const override {
    return ViewProps::getDiffProps(prevProps);
  }
#endif
};

class NucCssViewEventEmitter final : public ViewEventEmitter {
 public:
  using ViewEventEmitter::ViewEventEmitter;
};

} // namespace facebook::react
#else
#error "NucRnSpec codegen headers (<react/renderer/components/NucRnSpec/Props.h> and EventEmitters.h>) not found; run React Native codegen."
#endif
