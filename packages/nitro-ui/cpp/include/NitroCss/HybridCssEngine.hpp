#pragma once

#include <NitroCss/HybridCssEngineSpec.hpp>

namespace margelo::nitro::css {

// A thin layer over nucss's engine (nucss_engine.h). The engine's state is per UI
// thread, so every instance talks to the same engine.
class HybridCssEngine final : public HybridCssEngineSpec {
public:
  HybridCssEngine() = default;

  void setStylesheet(const ArrayBuffer& bytes) override;
  double setElement(double layoutNodePtr, double element) override;
  double setClassName(double layoutNodePtr, const std::string& className) override;
  void setInlineMask(double layoutNodePtr, double mask) override;
  void setDisplay(double layoutNodePtr, double display) override;
  double documentRoot() override;
  void setPress(double layoutNodePtr, double id) override;
  void setRunInline(double layoutNodePtr, double flags, double color, double fontSize, double fontWeight) override;
  void setPressListener(const Callback<void(double, bool)>& listener) override;
  void setInlinePaint(double layoutNodePtr, const std::string& names) override;
  void setStates(double layoutNodePtr, double states) override;
  void setFlags(double layoutNodePtr, double flags) override;
  void setAttribute(double layoutNodePtr, const std::string& name, const std::optional<std::string>& value) override;
  double stylesheetStates() override;
  std::vector<std::string> imageKeys() override;
  void relayout() override;
  void setDark(bool dark) override;
  void setEnvironment(double width, double height, bool dark, double textScale, double safeTop,
                      double safeRight, double safeBottom, double safeLeft) override;
  void setMotionEvents(double layoutNodePtr, double mask) override;
  void setMotionListener(
      const Callback<void(double /* layoutNodePtr */, double /* kind */, const std::string& /* name */,
                          double /* elapsed */)>& listener) override;
  std::optional<std::variant<std::string, double>> rootValue(const std::string& name) override;
  bool isDark() override;
  void setValuesListener(const Callback<void()>& listener) override;
  bool setCustomProperty(double layoutNodePtr, const std::string& name,
                         const std::optional<std::string>& value) override;
  std::optional<std::variant<std::string, double>> nodeValue(double layoutNodePtr,
                                                             const std::string& name) override;
  void watchNodeValue(double layoutNodePtr, const std::string& name) override;
  void unwatchNodeValue(double layoutNodePtr, const std::string& name) override;
  void setNodeValuesListener(
      const Callback<void(double /* layoutNodePtr */, const std::string& /* name */,
                          bool /* gone */)>& listener) override;
};

} // namespace margelo::nitro::css
