#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <mutex>
#include <string>
#include <string_view>
#include <unordered_map>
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
