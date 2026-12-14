#include "NucRnTargetRegistry.h"

#include <string_view>

namespace nucss::rnlite {

namespace {

constexpr char kRecordSep = '\x1e';
constexpr char kEntrySep = '\x1f';

CssChannel parseChannelCode(std::string_view sv) {
  if (sv.size() == 1 && sv[0] >= '1' && sv[0] <= '7') {
    return static_cast<CssChannel>(sv[0] - '0');
  }
  return CssChannel::None;
}

uint32_t sanitizeComponentKind(uint32_t kind) {
  if (kind <= NUC_RN_KIND_TEXT_SPAN) {
    return kind;
  }
  return NUC_RN_KIND_VIEW;
}

std::vector<TargetPropMapping> parseMappingsEncoded(const std::string& encoded) {
  std::vector<TargetPropMapping> out;
  if (encoded.empty()) {
    return out;
  }
  size_t start = 0;
  const size_t n = encoded.size();
  while (start <= n) {
    size_t nextEntry = encoded.find(kEntrySep, start);
    const size_t end = (nextEntry == std::string::npos) ? n : nextEntry;
    if (end > start) {
      std::string_view entry(encoded.data() + start, end - start);
      std::string_view fields[6];
      size_t fieldCount = 0;
      size_t fStart = 0;
      while (fieldCount < 6 && fStart <= entry.size()) {
        size_t sep = entry.find(kRecordSep, fStart);
        const size_t fEnd = (sep == std::string_view::npos) ? entry.size() : sep;
        fields[fieldCount++] = entry.substr(fStart, fEnd - fStart);
        if (sep == std::string_view::npos) {
          break;
        }
        fStart = sep + 1;
      }

      if (fieldCount >= 2) {
        const CssChannel ch = parseChannelCode(fields[0]);
        if (ch != CssChannel::None && !fields[1].empty()) {
          TargetPropMapping m{};
          m.channel = ch;
          m.propName = std::string(fields[1]);
          m.respectInlineProp = (fieldCount < 3 || fields[2] != "0");
          m.inlineKey = (fieldCount >= 4 && !fields[3].empty()) ? std::string(fields[3])
                                                                : m.propName;
          m.fallbackChannel = (fieldCount >= 5) ? parseChannelCode(fields[4]) : CssChannel::None;
          m.resetWithNull = (fieldCount < 6 || fields[5] != "0");
          out.push_back(std::move(m));
        }
      }
    }
    if (nextEntry == std::string::npos) {
      break;
    }
    start = nextEntry + 1;
  }
  return out;
}

void addRule(
    TargetTable& table,
    std::initializer_list<const char*> names,
    uint32_t kind,
    uint32_t flags,
    std::vector<TargetPropMapping> mappings = {}) {
  for (const char* name : names) {
    TargetRule rule{};
    rule.componentName = name;
    rule.componentKind = kind;
    rule.flags = flags;
    rule.mappings = mappings;
    rule.isCustom = false;
    table.emplace(rule.componentName, std::move(rule));
  }
}

} // namespace

NucRnTargetRegistry& NucRnTargetRegistry::instance() {
  static NucRnTargetRegistry sInstance;
  return sInstance;
}

NucRnTargetRegistry::NucRnTargetRegistry()
    : currentTable_(std::make_shared<const TargetTable>(buildDefaultTable())) {}

TargetTable NucRnTargetRegistry::buildDefaultTable() {
  TargetTable table;
  table.reserve(40);

  // View & scroll content containers
  addRule(table, {"View", "RCTView"}, NUC_RN_KIND_VIEW, kTargetFlagNone);
#ifdef NUC_RN_FULL
  // The commit hook clears visual masks when CssPaint owns the view. NativePaint needs
  // standard props for dynamic updates and Android's first-mount preallocation delta.
  addRule(table, {"NucCssView"}, NUC_RN_KIND_CSS_VIEW, kTargetFlagNone);
#endif
  addRule(
      table,
      {"ScrollContentView", "RCTScrollContentView", "AndroidHorizontalScrollContentView"},
      NUC_RN_KIND_VIEW,
      kTargetFlagNone);

  // Outer Paragraph (<Text>) vs nested TextSpan (<Text> inside <Text>, Fabric name "Text").
  addRule(
      table,
      {"Paragraph", "SelectableParagraph", "RCTText"},
      NUC_RN_KIND_TEXT,
      kTargetFlagNone);
  addRule(
      table,
      {"Text", "VirtualText", "RCTVirtualText"},
      NUC_RN_KIND_TEXT_SPAN,
      kTargetFlagSkipLayout | kTargetFlagSkipStandardVisuals);

  // TextInput
  addRule(
      table,
      {
          "TextInput",
          "AndroidTextInput",
          "SinglelineTextInput",
          "MultilineTextInput",
          "RCTSinglelineTextInputView",
          "RCTMultilineTextInputView",
      },
      NUC_RN_KIND_TEXT_INPUT,
      kTargetFlagNone);

  // ScrollView
  addRule(
      table,
      {"ScrollView", "RCTScrollView", "AndroidHorizontalScrollView"},
      NUC_RN_KIND_SCROLL_VIEW,
      kTargetFlagNone);

  // react-native-svg
  addRule(
      table,
      {"RNSVGSvgView", "RNSVGSvgViewAndroid"},
      NUC_RN_KIND_SVG,
      kTargetFlagSkipBackgroundColor | kTargetFlagSkipStandardVisuals |
          kTargetFlagInvalidateSvgOnColor,
      {
          TargetPropMapping{
              .channel = CssChannel::Color,
              .propName = "color",
              .respectInlineProp = true,
              .inlineKey = "color",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = false,
          },
          TargetPropMapping{
              .channel = CssChannel::Opacity,
              .propName = "opacity",
              .respectInlineProp = true,
              .inlineKey = "opacity",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = true,
          },
      });

  // expo-symbols (SymbolView / RNSymbolView): accent-color wins over inherited color.
  addRule(
      table,
      {"SymbolView", "RNSymbolView"},
      NUC_RN_KIND_SYMBOL,
      kTargetFlagNone,
      {
          TargetPropMapping{
              .channel = CssChannel::TintColor,
              .propName = "tintColor",
              .respectInlineProp = true,
              .inlineKey = "tintColor",
              .fallbackChannel = CssChannel::Color,
              .resetWithNull = true,
          },
      });

  // ActivityIndicator
  addRule(
      table,
      {"ActivityIndicatorView", "RCTActivityIndicatorView", "AndroidProgressBar"},
      NUC_RN_KIND_ACTIVITY_INDICATOR,
      kTargetFlagSkipStandardVisuals,
      {
          TargetPropMapping{
              .channel = CssChannel::Color,
              .propName = "color",
              .respectInlineProp = true,
              .inlineKey = "color",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = true,
          },
          TargetPropMapping{
              .channel = CssChannel::Opacity,
              .propName = "opacity",
              .respectInlineProp = true,
              .inlineKey = "opacity",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = true,
          },
      });

  // @callstack/liquid-glass & expo-glass-effect
  addRule(
      table,
      {"LiquidGlassView", "ExpoGlassView"},
      NUC_RN_KIND_LIQUID_GLASS,
      kTargetFlagSkipBackgroundColor | kTargetFlagSkipOpacity,
      {
          TargetPropMapping{
              .channel = CssChannel::TintColor,
              .propName = "tintColor",
              .respectInlineProp = true,
              .inlineKey = "tintColor",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = true,
          },
      });

  // Switch (iOS uses `onTintColor` for ON accent; Android uses `trackColorForTrue`).
  addRule(
      table,
      {"Switch", "RCTSwitch"},
      NUC_RN_KIND_SWITCH,
      kTargetFlagNone,
      {
          TargetPropMapping{
              .channel = CssChannel::TintColor,
              .propName = "onTintColor",
              .respectInlineProp = true,
              .inlineKey = "onTintColor",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = true,
          },
      });
  addRule(
      table,
      {"AndroidSwitch"},
      NUC_RN_KIND_SWITCH,
      kTargetFlagNone,
      {
          TargetPropMapping{
              .channel = CssChannel::TintColor,
              .propName = "trackColorForTrue",
              .respectInlineProp = true,
              .inlineKey = "trackColorForTrue",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = true,
          },
      });

  // Image: `object-fit` -> `resizeMode`, `accent-color` ONLY -> `tintColor` (template images).
  addRule(
      table,
      {"Image", "RCTImageView"},
      NUC_RN_KIND_IMAGE,
      kTargetFlagNone,
      {
          TargetPropMapping{
              .channel = CssChannel::ObjectFit,
              .propName = "resizeMode",
              .respectInlineProp = true,
              .inlineKey = "resizeMode",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = true,
          },
          TargetPropMapping{
              .channel = CssChannel::TintColor,
              .propName = "tintColor",
              .respectInlineProp = true,
              .inlineKey = "tintColor",
              .fallbackChannel = CssChannel::None,
              .resetWithNull = true,
          },
      });

  return table;
}

std::shared_ptr<const TargetTable> NucRnTargetRegistry::snapshot() const {
  std::lock_guard<std::mutex> lock(writeMutex_);
  return currentTable_;
}

const TargetRule* NucRnTargetRegistry::findRule(
    const TargetTable& table,
    const char* componentName) {
  if (componentName == nullptr || componentName[0] == '\0') {
    return nullptr;
  }
  auto it = table.find(std::string_view(componentName));
  return (it != table.end()) ? &it->second : nullptr;
}

uint32_t NucRnTargetRegistry::classify(const TargetTable& table, const char* componentName) {
  const TargetRule* rule = findRule(table, componentName);
  return (rule != nullptr) ? rule->componentKind : NUC_RN_KIND_VIEW;
}

bool NucRnTargetRegistry::registerCustomTarget(
    const std::string& componentName,
    uint32_t componentKind,
    uint32_t flags,
    const std::string& mappingsEncoded,
    uint32_t* outSanitizedKind) {
  if (componentName.empty()) {
    return false;
  }
  const uint32_t sanitizedKind = sanitizeComponentKind(componentKind);
  TargetRule rule{};
  rule.componentName = componentName;
  rule.componentKind = sanitizedKind;
  rule.flags = flags;
  rule.mappings = parseMappingsEncoded(mappingsEncoded);
  rule.isCustom = true;

  {
    std::lock_guard<std::mutex> lock(writeMutex_);
    auto next = std::make_shared<TargetTable>(*currentTable_);
    next->insert_or_assign(componentName, std::move(rule));
    currentTable_ = std::move(next);
  }
  if (outSanitizedKind != nullptr) {
    *outSanitizedKind = sanitizedKind;
  }
  return true;
}

} // namespace nucss::rnlite
