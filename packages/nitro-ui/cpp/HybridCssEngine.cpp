#include <NitroCss/HybridCssEngine.hpp>

#include <bit>
#include <cstdio>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <variant>
#include <stdexcept>
#include <string>
#include <vector>

// The engine's functions, defined by the Rust library of the layout provider @nucss/nitro-ui/layout,
// which the app links (see crates/nucss-engine/include/nucss_engine.h).
extern "C" {
struct NLNode;
int32_t nuc_set_stylesheet(const uint8_t* bytes, size_t length);
void nuc_set_dark(bool dark);
void nuc_relayout(void);
uint8_t nuc_stylesheet_states(void);
size_t nuc_image_keys(uint8_t* out, size_t capacity);
uint8_t nuc_node_states(struct NLNode* node);
void nuc_set_environment(float width, float height, bool dark, float text_scale, float safe_top,
                         float safe_right, float safe_bottom, float safe_left);
void nuc_node_set_element(struct NLNode* node, uint16_t element);
void nuc_node_set_class_name(struct NLNode* node, const char* text, size_t length);
void nuc_node_set_states(struct NLNode* node, uint8_t states);
void nuc_node_set_flags(struct NLNode* node, uint8_t flags);
void nuc_node_set_attribute(struct NLNode* node, const char* name, size_t name_length, const char* value,
                            size_t value_length);
void nuc_node_set_inline_mask(struct NLNode* node, uint64_t mask);
void nuc_node_set_inline_paint(struct NLNode* node, const char* names, size_t length);
void nuc_node_set_motion_events(struct NLNode* node, uint8_t mask);
void nuc_set_motion_listener(void (*event)(struct NLNode* node, uint8_t kind, const char* name, size_t length,
                                           double elapsed));
int32_t nuc_root_value(const char* name, size_t length, uint32_t* rgba, double* number, const char** text,
                       size_t* text_length);
bool nuc_dark(void);
void nuc_set_values_listener(void (*changed)(void));
void nuc_node_set_display(struct NLNode* node, uint8_t display);
struct NLNode* nuc_document_root(void);
void nuc_node_set_press(struct NLNode* node, uint32_t id);
void nuc_run_set_inline(struct NLNode* run, uint8_t flags, uint32_t rgba, float font_size, uint16_t font_weight);
void nuc_set_press_listener(void (*pressed)(uint32_t id, bool gone));
bool nuc_node_set_var(struct NLNode* node, const char* name, size_t name_length, const char* value,
                      size_t value_length);
int32_t nuc_node_value(struct NLNode* node, const char* name, size_t length, uint32_t* rgba, double* number,
                       const char** text, size_t* text_length);
void nuc_node_watch_value(struct NLNode* node, const char* name, size_t length);
void nuc_node_unwatch_value(struct NLNode* node, const char* name, size_t length);
void nuc_set_node_values_listener(void (*changed)(struct NLNode* node, const char* name, size_t length, bool gone));
}

namespace margelo::nitro::css {
namespace {

  // A view's `layoutNodePtr` is the node's address as the bits of a double (NitroUI's
  // Handle.cpp does the same).
  NLNode* node(double handle) {
    static_assert(sizeof(NLNode*) == sizeof(double));
    return std::bit_cast<NLNode*>(handle);
  }

  // The JS function that receives motion events. One per UI thread, like the engine's state.
  using MotionListener = Callback<void(double, double, const std::string&, double)>;
  std::optional<MotionListener>& motionListener() {
    static std::optional<MotionListener> listener;
    return listener;
  }

  // The engine's motion event hook: called on the UI thread from the engine's tick (a timer or a
  // display link), never from inside a layout. Nothing may be thrown back through the engine.
  void onMotionEvent(NLNode* n, uint8_t kind, const char* name, size_t length, double elapsed) {
    auto& listener = motionListener();
    if (!listener.has_value()) return;
    try {
      listener->callSync(std::bit_cast<double>(n), static_cast<double>(kind), std::string(name, length), elapsed);
    } catch (...) {
      // A handler that throws has no caller to tell: the event is dropped.
    }
  }

  // The JS function that receives presses on texts and nested texts. One per UI thread.
  std::optional<Callback<void(double, bool)>>& pressListener() {
    static std::optional<Callback<void(double, bool)>> listener;
    return listener;
  }

  // The engine's press hook: called on the UI thread from a touch on a text or from the package's own calls, never
  // from inside a layout or a node's destruction. Nothing may be thrown back through the engine.
  void onPress(uint32_t id, bool gone) {
    auto& listener = pressListener();
    if (!listener.has_value()) return;
    try {
      listener->callSync(static_cast<double>(id), gone);
    } catch (...) {
      // A handler that throws has no caller to tell.
    }
  }

  // The JS function told when the values JS reads may have changed. One per UI thread.
  std::optional<Callback<void()>>& valuesListener() {
    static std::optional<Callback<void()>> listener;
    return listener;
  }

  // Called by the engine after a change, outside any layout. Nothing may be thrown back through it.
  void onValuesChanged() {
    auto& listener = valuesListener();
    if (!listener.has_value()) return;
    try {
      listener->callSync();
    } catch (...) {
      // A listener that throws has no caller to tell.
    }
  }

  // The JS function told when a watched node's custom property changed or the node was destroyed.
  using NodeValuesListener = Callback<void(double, const std::string&, bool)>;
  std::optional<NodeValuesListener>& nodeValuesListener() {
    static std::optional<NodeValuesListener> listener;
    return listener;
  }

  // Called by the engine outside any layout. Nothing may be thrown back through it.
  void onNodeValuesChanged(NLNode* n, const char* name, size_t length, bool gone) {
    auto& listener = nodeValuesListener();
    if (!listener.has_value()) return;
    try {
      listener->callSync(std::bit_cast<double>(n), name != nullptr ? std::string(name, length) : std::string(), gone);
    } catch (...) {
      // A listener that throws has no caller to tell.
    }
  }

  // nuc_root_value / nuc_node_value's kinds (nucss_engine.h).
  constexpr int32_t kValueColor = 1;
  constexpr int32_t kValueNumber = 2;
  constexpr int32_t kValueText = 3;

  std::optional<std::variant<std::string, double>> decodeValue(int32_t kind, uint32_t rgba, double number,
                                                               const char* text, size_t length) {
    switch (kind) {
      case kValueColor: {
        char hex[10];
        std::snprintf(hex, sizeof(hex), "#%08x", rgba);
        return std::string(hex);
      }
      case kValueNumber:
        return number;
      case kValueText:
        return std::string(text, length);
      default:
        return std::nullopt;
    }
  }

} // namespace

void HybridCssEngine::setStylesheet(const ArrayBuffer& bytes) {
  if (bytes.data() == nullptr || nuc_set_stylesheet(bytes.data(), bytes.size()) != 0) {
    throw std::invalid_argument("nucss: these bytes are not a stylesheet from nuc-css.");
  }
}

double HybridCssEngine::setElement(double layoutNodePtr, double element) {
  NLNode* n = node(layoutNodePtr);
  nuc_node_set_element(n, static_cast<uint16_t>(element));
  return static_cast<double>(nuc_node_states(n));
}

double HybridCssEngine::setClassName(double layoutNodePtr, const std::string& className) {
  NLNode* n = node(layoutNodePtr);
  nuc_node_set_class_name(n, className.data(), className.size());
  return static_cast<double>(nuc_node_states(n));
}

void HybridCssEngine::setInlineMask(double layoutNodePtr, double mask) {
  nuc_node_set_inline_mask(node(layoutNodePtr), static_cast<uint64_t>(mask));
}

double HybridCssEngine::documentRoot() {
  return std::bit_cast<double>(nuc_document_root());
}

void HybridCssEngine::setPress(double layoutNodePtr, double id) {
  nuc_node_set_press(node(layoutNodePtr), static_cast<uint32_t>(id));
}

void HybridCssEngine::setRunInline(double layoutNodePtr, double flags, double color, double fontSize,
                                   double fontWeight) {
  nuc_run_set_inline(node(layoutNodePtr), static_cast<uint8_t>(flags), static_cast<uint32_t>(color),
                     static_cast<float>(fontSize), static_cast<uint16_t>(fontWeight));
}

void HybridCssEngine::setPressListener(const Callback<void(double, bool)>& listener) {
  pressListener() = listener;
  nuc_set_press_listener(onPress);
}

void HybridCssEngine::setDisplay(double layoutNodePtr, double display) {
  nuc_node_set_display(node(layoutNodePtr), static_cast<uint8_t>(display));
}

void HybridCssEngine::setInlinePaint(double layoutNodePtr, const std::string& names) {
  nuc_node_set_inline_paint(node(layoutNodePtr), names.data(), names.size());
}

void HybridCssEngine::setStates(double layoutNodePtr, double states) {
  nuc_node_set_states(node(layoutNodePtr), static_cast<uint8_t>(states));
}

void HybridCssEngine::setFlags(double layoutNodePtr, double flags) {
  nuc_node_set_flags(node(layoutNodePtr), static_cast<uint8_t>(flags));
}

void HybridCssEngine::setAttribute(double layoutNodePtr, const std::string& name,
                                   const std::optional<std::string>& value) {
  if (value.has_value()) {
    nuc_node_set_attribute(node(layoutNodePtr), name.data(), name.size(), value->data(), value->size());
  } else {
    nuc_node_set_attribute(node(layoutNodePtr), name.data(), name.size(), nullptr, 0);
  }
}

double HybridCssEngine::stylesheetStates() {
  return static_cast<double>(nuc_stylesheet_states());
}

std::vector<std::string> HybridCssEngine::imageKeys() {
  // The keys, each ended by a 0 byte, into a buffer of the size the engine asks for.
  std::string all(nuc_image_keys(nullptr, 0), '\0');
  if (!all.empty()) nuc_image_keys(reinterpret_cast<uint8_t*>(all.data()), all.size());
  std::vector<std::string> keys;
  size_t start = 0;
  for (size_t i = 0; i < all.size(); i++) {
    if (all[i] == '\0') {
      keys.emplace_back(all, start, i - start);
      start = i + 1;
    }
  }
  return keys;
}

void HybridCssEngine::relayout() {
  nuc_relayout();
}

void HybridCssEngine::setDark(bool dark) {
  nuc_set_dark(dark);
}

void HybridCssEngine::setMotionEvents(double layoutNodePtr, double mask) {
  nuc_node_set_motion_events(node(layoutNodePtr), static_cast<uint8_t>(mask));
}

void HybridCssEngine::setMotionListener(
    const Callback<void(double, double, const std::string&, double)>& listener) {
  motionListener() = listener;
  nuc_set_motion_listener(onMotionEvent);
}

void HybridCssEngine::setEnvironment(double width, double height, bool dark, double textScale,
                                     double safeTop, double safeRight, double safeBottom, double safeLeft) {
  nuc_set_environment(static_cast<float>(width), static_cast<float>(height), dark, static_cast<float>(textScale),
                      static_cast<float>(safeTop), static_cast<float>(safeRight), static_cast<float>(safeBottom),
                      static_cast<float>(safeLeft));
}

std::optional<std::variant<std::string, double>> HybridCssEngine::rootValue(const std::string& name) {
  uint32_t rgba = 0;
  double number = 0;
  const char* text = nullptr;
  size_t length = 0;
  const int32_t kind = nuc_root_value(name.data(), name.size(), &rgba, &number, &text, &length);
  return decodeValue(kind, rgba, number, text, length);
}

bool HybridCssEngine::isDark() {
  return nuc_dark();
}

void HybridCssEngine::setValuesListener(const Callback<void()>& listener) {
  valuesListener() = listener;
  nuc_set_values_listener(onValuesChanged);
}

bool HybridCssEngine::setCustomProperty(double layoutNodePtr, const std::string& name,
                                        const std::optional<std::string>& value) {
  if (value.has_value()) {
    return nuc_node_set_var(node(layoutNodePtr), name.data(), name.size(), value->data(), value->size());
  }
  return nuc_node_set_var(node(layoutNodePtr), name.data(), name.size(), nullptr, 0);
}

std::optional<std::variant<std::string, double>> HybridCssEngine::nodeValue(double layoutNodePtr,
                                                                            const std::string& name) {
  uint32_t rgba = 0;
  double number = 0;
  const char* text = nullptr;
  size_t length = 0;
  const int32_t kind = nuc_node_value(node(layoutNodePtr), name.data(), name.size(), &rgba, &number, &text, &length);
  return decodeValue(kind, rgba, number, text, length);
}

void HybridCssEngine::watchNodeValue(double layoutNodePtr, const std::string& name) {
  nuc_node_watch_value(node(layoutNodePtr), name.data(), name.size());
}

void HybridCssEngine::unwatchNodeValue(double layoutNodePtr, const std::string& name) {
  nuc_node_unwatch_value(node(layoutNodePtr), name.data(), name.size());
}

void HybridCssEngine::setNodeValuesListener(
    const Callback<void(double, const std::string&, bool)>& listener) {
  nodeValuesListener() = listener;
  nuc_set_node_values_listener(onNodeValuesChanged);
}

} // namespace margelo::nitro::css
