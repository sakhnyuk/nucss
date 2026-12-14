#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <mutex>
#include <string>
#include <string_view>
#include <unordered_map>
#include <utility>
#include <vector>

#include "nucss_rn.h"

namespace nucss::rnlite {

enum class CssChannel : uint8_t {
  None = 0,
  Color = 1,
  TintColor = 2,
  BackgroundColor = 3,
  BorderColor = 4,
  Opacity = 5,
  FontSize = 6,
  ObjectFit = 7,
};

enum TargetRuleFlags : uint32_t {
  kTargetFlagNone = 0u,
  kTargetFlagSkipBackgroundColor = 1u << 0,
  kTargetFlagSkipOpacity = 1u << 1,
  kTargetFlagSkipStandardVisuals = 1u << 2,
  kTargetFlagSkipLayout = 1u << 3,
  kTargetFlagInvalidateSvgOnColor = 1u << 4,
};

struct TargetPropMapping {
  CssChannel channel{CssChannel::None};
  std::string propName;
  bool respectInlineProp{true};
  std::string inlineKey;
  CssChannel fallbackChannel{CssChannel::None};
  bool resetWithNull{true};
};

struct TargetRule {
  std::string componentName;
  uint32_t componentKind{NUC_RN_KIND_VIEW};
  uint32_t flags{kTargetFlagNone};
  std::vector<TargetPropMapping> mappings;
  bool isCustom{false};
};

// Hashes component names so the table is looked up by `std::string_view`, without building a
// `std::string` per node.
struct TargetNameHash {
  using is_transparent = void;
  size_t operator()(std::string_view name) const noexcept { return std::hash<std::string_view>{}(name); }
};

using TargetTable = std::unordered_map<std::string, TargetRule, TargetNameHash, std::equal_to<>>;

inline bool isBuiltinAndroidSvg(const TargetRule* rule) {
  return rule && !rule->isCustom && rule->componentKind == NUC_RN_KIND_SVG &&
      rule->componentName == "RNSVGSvgViewAndroid";
}

// Android's sparse props may lose the React color long before an !important
// rule is removed. Keep only that input, independently of the CSS clone.
// A null entry in a speculative commit removes the committed value on success.
template <class Colors, class Tag, class Raw>
void stageSvgColor(Colors& changes, Tag tag, const Raw* fresh, bool removed) {
  if (removed) {
    // An unmounted predecessor can contribute stale keys to a merged raw map.
    changes.insert_or_assign(tag, nullptr);
  } else if (fresh && fresh->count("color")) {
    changes.insert_or_assign(tag, fresh->at("color"));
  }
}

template <class Colors>
void commitSvgColors(Colors& colors, Colors& changes) {
  for (auto& [tag, value] : changes) {
    if (value.isNull()) {
      colors.erase(tag);
    } else {
      colors.insert_or_assign(tag, std::move(value));
    }
  }
}

inline constexpr int32_t kAndroidSvgDefaultColor = static_cast<int32_t>(0xff000000u);

template <class Colors, class Tag, class Raw>
bool restoreSvgColor(
    const TargetRule* rule, const Colors& colors, const Colors& changes, Tag tag,
    uint64_t appliedText, uint64_t presentText, Raw& patch) {
  if (!(appliedText & ~presentText & NUC_RN_TEXT_COLOR) || !isBuiltinAndroidSvg(rule)) {
    return false;
  }
  const auto& source = changes.count(tag) ? changes : colors;
  auto it = source.find(tag);
  if (it != source.end() && !it->second.isNull()) {
    patch["color"] = it->second; // Includes explicit transparent and platform colors.
  } else {
    // SvgView starts with Color.BLACK. Its null setter installs transparent zero.
    patch["color"] = static_cast<int64_t>(kAndroidSvgDefaultColor);
  }
  return true;
}

class NucRnTargetRegistry {
 public:
  static NucRnTargetRegistry& instance();

  // Returns an immutable snapshot of the current target table (1 leaf-mutex acquire per commit;
  // all lookups during diffWalk and applyClones are completely lock-free).
  std::shared_ptr<const TargetTable> snapshot() const;

  static const TargetRule* findRule(const TargetTable& table, const char* componentName);
  static uint32_t classify(const TargetTable& table, const char* componentName);

  // Registers or updates a custom Fabric component target from JS `registerCssTarget()`.
  // `mappingsEncoded` uses `\x1f` entry separator and `\x1e` field separator:
  // `<channelCode>\x1e<propName>\x1e<respectInline:0|1>\x1e<inlineKey>\x1e<fallbackCode>\x1e<resetWithNull:0|1>`
  bool registerCustomTarget(
      const std::string& componentName,
      uint32_t componentKind,
      uint32_t flags,
      const std::string& mappingsEncoded,
      uint32_t* outSanitizedKind = nullptr);

 private:
  NucRnTargetRegistry();

  static TargetTable buildDefaultTable();

  mutable std::mutex writeMutex_;
  std::shared_ptr<const TargetTable> currentTable_;
};

} // namespace nucss::rnlite
