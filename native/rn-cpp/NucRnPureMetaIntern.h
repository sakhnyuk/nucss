#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <string>
#include <string_view>

namespace nucss::rnlite {

// Key of the table that shares one metadata object between nodes carrying only a class name and
// inline flags. Lookups take a `PureMetaInternView`, so a hit never copies the class name.
struct PureMetaInternKey {
  std::string className;
  uint32_t inlineFlags{0};
};

struct PureMetaInternView {
  std::string_view className;
  uint32_t inlineFlags{0};
};

struct PureMetaInternKeyHash {
  using is_transparent = void;

  size_t operator()(const PureMetaInternView& k) const noexcept {
    size_t h = std::hash<std::string_view>{}(k.className);
    h ^= static_cast<size_t>(k.inlineFlags) * 0x9e3779b97f4a7c15ULL + 0x9e3779b9 + (h << 6) + (h >> 2);
    return h;
  }
  size_t operator()(const PureMetaInternKey& k) const noexcept {
    return (*this)(PureMetaInternView{k.className, k.inlineFlags});
  }
};

struct PureMetaInternKeyEqual {
  using is_transparent = void;

  static PureMetaInternView view(const PureMetaInternKey& k) noexcept {
    return PureMetaInternView{k.className, k.inlineFlags};
  }
  static PureMetaInternView view(const PureMetaInternView& k) noexcept { return k; }

  template <typename A, typename B>
  bool operator()(const A& a, const B& b) const noexcept {
    const PureMetaInternView va = view(a);
    const PureMetaInternView vb = view(b);
    return va.inlineFlags == vb.inlineFlags && va.className == vb.className;
  }
};

} // namespace nucss::rnlite
