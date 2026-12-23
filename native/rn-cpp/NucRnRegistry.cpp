#include "NucRnRegistry.h"

#include <algorithm>
#include <cstring>
#include <string_view>

#include "NucRnMotion.h"
#include "NucRnPrealloc.h"
/* === rn-targets-states === */
#include "NucRnTargetRegistry.h"
/* === /rn-targets-states === */

namespace nucss::rnlite {

using namespace facebook::react;

namespace {

constexpr char kRecordSep = '\x1e';
constexpr char kEntrySep = '\x1f';

constexpr uint64_t kAllPaddingMask =
    NUC_RN_LAYOUT_PADDING_TOP | NUC_RN_LAYOUT_PADDING_RIGHT |
    NUC_RN_LAYOUT_PADDING_BOTTOM | NUC_RN_LAYOUT_PADDING_LEFT;
constexpr uint64_t kAllMarginMask =
    NUC_RN_LAYOUT_MARGIN_TOP | NUC_RN_LAYOUT_MARGIN_RIGHT |
    NUC_RN_LAYOUT_MARGIN_BOTTOM | NUC_RN_LAYOUT_MARGIN_LEFT;
constexpr uint64_t kAllInsetMask =
    NUC_RN_LAYOUT_TOP | NUC_RN_LAYOUT_RIGHT |
    NUC_RN_LAYOUT_BOTTOM | NUC_RN_LAYOUT_LEFT;
constexpr uint64_t kAllBorderWidthMask =
    NUC_RN_LAYOUT_BORDER_TOP_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH |
    NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH | NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;
constexpr uint64_t kAllBorderColorMask =
    NUC_RN_VISUAL_BORDER_TOP_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR |
    NUC_RN_VISUAL_BORDER_BOTTOM_COLOR | NUC_RN_VISUAL_BORDER_LEFT_COLOR;
constexpr uint64_t kAllBorderRadiusMask =
    NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS | NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS |
    NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS | NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;

void mapInlineKeyToMask(std::string_view key, InlineStyleMasks& masks) {
  // Layout properties & RN shorthands
  if (key == "display") {
    masks.layoutMask |= NUC_RN_LAYOUT_DISPLAY;
  } else if (key == "position") {
    masks.layoutMask |= NUC_RN_LAYOUT_POSITION;
  } else if (key == "flexDirection") {
    masks.layoutMask |= NUC_RN_LAYOUT_FLEX_DIRECTION;
  } else if (key == "flexWrap") {
    masks.layoutMask |= NUC_RN_LAYOUT_FLEX_WRAP;
  } else if (key == "justifyContent") {
    masks.layoutMask |= NUC_RN_LAYOUT_JUSTIFY_CONTENT;
  } else if (key == "alignItems") {
    masks.layoutMask |= NUC_RN_LAYOUT_ALIGN_ITEMS;
  } else if (key == "alignSelf") {
    masks.layoutMask |= NUC_RN_LAYOUT_ALIGN_SELF;
  } else if (key == "alignContent") {
    masks.layoutMask |= NUC_RN_LAYOUT_ALIGN_CONTENT;
  } else if (key == "flex") {
    masks.layoutMask |=
        NUC_RN_LAYOUT_FLEX_GROW | NUC_RN_LAYOUT_FLEX_SHRINK | NUC_RN_LAYOUT_FLEX_BASIS;
  } else if (key == "flexGrow") {
    masks.layoutMask |= NUC_RN_LAYOUT_FLEX_GROW;
  } else if (key == "flexShrink") {
    masks.layoutMask |= NUC_RN_LAYOUT_FLEX_SHRINK;
  } else if (key == "flexBasis") {
    masks.layoutMask |= NUC_RN_LAYOUT_FLEX_BASIS;
  } else if (key == "gap") {
    masks.layoutMask |= NUC_RN_LAYOUT_ROW_GAP | NUC_RN_LAYOUT_COLUMN_GAP;
  } else if (key == "rowGap") {
    masks.layoutMask |= NUC_RN_LAYOUT_ROW_GAP;
  } else if (key == "columnGap") {
    masks.layoutMask |= NUC_RN_LAYOUT_COLUMN_GAP;
  } else if (key == "width") {
    masks.layoutMask |= NUC_RN_LAYOUT_WIDTH;
  } else if (key == "height") {
    masks.layoutMask |= NUC_RN_LAYOUT_HEIGHT;
  } else if (key == "minWidth") {
    masks.layoutMask |= NUC_RN_LAYOUT_MIN_WIDTH;
  } else if (key == "minHeight") {
    masks.layoutMask |= NUC_RN_LAYOUT_MIN_HEIGHT;
  } else if (key == "maxWidth") {
    masks.layoutMask |= NUC_RN_LAYOUT_MAX_WIDTH;
  } else if (key == "maxHeight") {
    masks.layoutMask |= NUC_RN_LAYOUT_MAX_HEIGHT;
  } else if (key == "aspectRatio") {
    masks.layoutMask |= NUC_RN_LAYOUT_ASPECT_RATIO;
  } else if (key == "padding") {
    masks.layoutMask |= kAllPaddingMask;
  } else if (key == "paddingHorizontal" || key == "paddingInline") {
    masks.layoutMask |= NUC_RN_LAYOUT_PADDING_LEFT | NUC_RN_LAYOUT_PADDING_RIGHT;
  } else if (key == "paddingVertical") {
    masks.layoutMask |= NUC_RN_LAYOUT_PADDING_TOP | NUC_RN_LAYOUT_PADDING_BOTTOM;
  } else if (key == "paddingTop") {
    masks.layoutMask |= NUC_RN_LAYOUT_PADDING_TOP;
  } else if (key == "paddingRight") {
    masks.layoutMask |= NUC_RN_LAYOUT_PADDING_RIGHT;
  } else if (key == "paddingBottom") {
    masks.layoutMask |= NUC_RN_LAYOUT_PADDING_BOTTOM;
  } else if (key == "paddingLeft") {
    masks.layoutMask |= NUC_RN_LAYOUT_PADDING_LEFT;
  } else if (key == "paddingStart" || key == "paddingEnd" ||
             key == "paddingInlineStart" || key == "paddingInlineEnd") {
    masks.layoutMask |= NUC_RN_LAYOUT_PADDING_LEFT | NUC_RN_LAYOUT_PADDING_RIGHT;
  } else if (key == "margin") {
    masks.layoutMask |= kAllMarginMask;
  } else if (key == "marginHorizontal") {
    masks.layoutMask |= NUC_RN_LAYOUT_MARGIN_LEFT | NUC_RN_LAYOUT_MARGIN_RIGHT;
  } else if (key == "marginVertical") {
    masks.layoutMask |= NUC_RN_LAYOUT_MARGIN_TOP | NUC_RN_LAYOUT_MARGIN_BOTTOM;
  } else if (key == "marginTop") {
    masks.layoutMask |= NUC_RN_LAYOUT_MARGIN_TOP;
  } else if (key == "marginRight") {
    masks.layoutMask |= NUC_RN_LAYOUT_MARGIN_RIGHT;
  } else if (key == "marginBottom") {
    masks.layoutMask |= NUC_RN_LAYOUT_MARGIN_BOTTOM;
  } else if (key == "marginLeft") {
    masks.layoutMask |= NUC_RN_LAYOUT_MARGIN_LEFT;
  } else if (key == "marginStart" || key == "marginEnd") {
    masks.layoutMask |= NUC_RN_LAYOUT_MARGIN_LEFT | NUC_RN_LAYOUT_MARGIN_RIGHT;
  } else if (key == "inset") {
    masks.layoutMask |= kAllInsetMask;
  } else if (key == "insetHorizontal") {
    masks.layoutMask |= NUC_RN_LAYOUT_LEFT | NUC_RN_LAYOUT_RIGHT;
  } else if (key == "insetVertical") {
    masks.layoutMask |= NUC_RN_LAYOUT_TOP | NUC_RN_LAYOUT_BOTTOM;
  } else if (key == "top") {
    masks.layoutMask |= NUC_RN_LAYOUT_TOP;
  } else if (key == "right") {
    masks.layoutMask |= NUC_RN_LAYOUT_RIGHT;
  } else if (key == "bottom") {
    masks.layoutMask |= NUC_RN_LAYOUT_BOTTOM;
  } else if (key == "left") {
    masks.layoutMask |= NUC_RN_LAYOUT_LEFT;
  } else if (key == "start" || key == "end") {
    masks.layoutMask |= NUC_RN_LAYOUT_LEFT | NUC_RN_LAYOUT_RIGHT;
  } else if (key == "overflow") {
    masks.layoutMask |= NUC_RN_LAYOUT_OVERFLOW;
  } else if (key == "direction") {
    masks.layoutMask |= NUC_RN_LAYOUT_DIRECTION;
  } else if (key == "zIndex") {
    masks.layoutMask |= NUC_RN_LAYOUT_Z_INDEX;
  } else if (key == "boxSizing") {
    masks.layoutMask |= NUC_RN_LAYOUT_BOX_SIZING;
  } else if (key == "borderWidth") {
    masks.layoutMask |= kAllBorderWidthMask;
  } else if (key == "borderTopWidth") {
    masks.layoutMask |= NUC_RN_LAYOUT_BORDER_TOP_WIDTH;
  } else if (key == "borderRightWidth") {
    masks.layoutMask |= NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
  } else if (key == "borderBottomWidth") {
    masks.layoutMask |= NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH;
  } else if (key == "borderLeftWidth") {
    masks.layoutMask |= NUC_RN_LAYOUT_BORDER_LEFT_WIDTH;
  } else if (key == "borderStartWidth" || key == "borderEndWidth") {
    masks.layoutMask |= NUC_RN_LAYOUT_BORDER_LEFT_WIDTH | NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH;
  }
  // Visual properties & RN shorthands
  else if (key == "backgroundColor") {
    masks.visualMask |= NUC_RN_VISUAL_BACKGROUND_COLOR;
  } else if (key == "borderColor") {
    masks.visualMask |= kAllBorderColorMask;
  } else if (key == "borderTopColor") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_TOP_COLOR;
  } else if (key == "borderRightColor") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
  } else if (key == "borderBottomColor") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_BOTTOM_COLOR;
  } else if (key == "borderLeftColor") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_LEFT_COLOR;
  } else if (key == "borderStartColor" || key == "borderEndColor") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_LEFT_COLOR | NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
  } else if (key == "borderStyle") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_STYLE;
  } else if (key == "borderRadius") {
    masks.visualMask |= kAllBorderRadiusMask;
  } else if (key == "borderTopLeftRadius" || key == "borderTopStartRadius") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
  } else if (key == "borderTopRightRadius" || key == "borderTopEndRadius") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS;
  } else if (key == "borderBottomRightRadius" || key == "borderBottomEndRadius") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
  } else if (key == "borderBottomLeftRadius" || key == "borderBottomStartRadius") {
    masks.visualMask |= NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
  } else if (key == "opacity") {
    masks.visualMask |= NUC_RN_VISUAL_OPACITY;
  } else if (key == "transform") {
    masks.visualMask |= NUC_RN_VISUAL_TRANSFORM;
  } else if (key == "transformOrigin") {
    masks.visualMask |= NUC_RN_VISUAL_TRANSFORM_ORIGIN;
  } else if (key == "boxShadow") {
    masks.visualMask |= NUC_RN_VISUAL_BOX_SHADOW;
  } else if (key == "filter") {
    masks.visualMask |= NUC_RN_VISUAL_FILTER;
  } else if (key == "pointerEvents") {
    masks.visualMask |= NUC_RN_VISUAL_POINTER_EVENTS;
  } else if (key == "backfaceVisibility") {
    masks.visualMask |= NUC_RN_VISUAL_BACKFACE_VISIBILITY;
  } else if (key == "outlineColor") {
    masks.visualMask |= NUC_RN_VISUAL_OUTLINE_COLOR;
  } else if (key == "outlineWidth") {
    masks.visualMask |= NUC_RN_VISUAL_OUTLINE_WIDTH;
  } else if (key == "outlineStyle") {
    masks.visualMask |= NUC_RN_VISUAL_OUTLINE_STYLE;
  } else if (key == "outlineOffset") {
    masks.visualMask |= NUC_RN_VISUAL_OUTLINE_OFFSET;
  } else if (key == "tintColor" || key == "onTintColor" || key == "trackColorForTrue") {
    masks.visualMask |= NUC_RN_VISUAL_TINT_COLOR;
  } else if (key == "objectFit" || key == "resizeMode") {
    masks.visualMask |= NUC_RN_VISUAL_OBJECT_FIT;
  } else if (key == "visibility") {
    masks.visualMask |= NUC_RN_VISUAL_VISIBILITY;
  } else if (key == "mixBlendMode") {
    masks.visualMask |= NUC_RN_VISUAL_MIX_BLEND_MODE;
  }
  // Text / inherited properties
  else if (key == "color") {
    masks.textMask |= NUC_RN_TEXT_COLOR;
  } else if (key == "fontFamily") {
    masks.textMask |= NUC_RN_TEXT_FONT_FAMILY;
  } else if (key == "fontSize") {
    masks.textMask |= NUC_RN_TEXT_FONT_SIZE;
  } else if (key == "fontWeight") {
    masks.textMask |= NUC_RN_TEXT_FONT_WEIGHT;
  } else if (key == "fontStyle") {
    masks.textMask |= NUC_RN_TEXT_FONT_STYLE;
  } else if (key == "lineHeight") {
    masks.textMask |= NUC_RN_TEXT_LINE_HEIGHT;
  } else if (key == "letterSpacing") {
    masks.textMask |= NUC_RN_TEXT_LETTER_SPACING;
  } else if (key == "textAlign") {
    masks.textMask |= NUC_RN_TEXT_TEXT_ALIGN;
  } else if (key == "textTransform") {
    masks.textMask |= NUC_RN_TEXT_TEXT_TRANSFORM;
  } else if (key == "textDecorationLine") {
    masks.textMask |= NUC_RN_TEXT_TEXT_DECORATION_LINE;
  } else if (key == "textDecorationColor") {
    masks.textMask |= NUC_RN_TEXT_TEXT_DECORATION_COLOR;
  } else if (key == "textDecorationStyle") {
    masks.textMask |= NUC_RN_TEXT_TEXT_DECORATION_STYLE;
  } else if (
      key == "textShadowColor" || key == "textShadowOffset" || key == "textShadowRadius") {
    masks.textMask |= NUC_RN_TEXT_TEXT_SHADOW;
  } else if (key == "userSelect" || key == "selectable") {
    masks.textMask |= NUC_RN_TEXT_USER_SELECT;
  } else if (key == "numberOfLines") {
    masks.textMask |= NUC_RN_TEXT_LINE_CLAMP | NUC_RN_TEXT_TEXT_WRAP_MODE;
  } else if (key == "fontVariant") {
    masks.textMask |= NUC_RN_TEXT_FONT_VARIANT;
  } else if (key == "placeholderTextColor") {
    masks.textMask |= NUC_RN_TEXT_PLACEHOLDER_COLOR;
  } else if (key == "ellipsizeMode") {
    masks.textMask |= NUC_RN_TEXT_TEXT_OVERFLOW;
  }
}

} // namespace

OwnedStylePatch::OwnedStylePatch(const NucRnStylePatch& src) : patch(src) {
  if (src.font_family != nullptr && src.font_family_len > 0) {
    fontFamily.assign(src.font_family, src.font_family_len);
  }
  if (src.transforms != nullptr && src.transform_len > 0) {
    transforms.assign(src.transforms, src.transforms + src.transform_len);
  }
  if (src.box_shadows != nullptr && src.box_shadow_len > 0) {
    boxShadows.assign(src.box_shadows, src.box_shadows + src.box_shadow_len);
  }
  if (src.filters != nullptr && src.filter_len > 0) {
    filters.assign(src.filters, src.filters + src.filter_len);
  }
  rebindPointers();
}

OwnedStylePatch::OwnedStylePatch(const OwnedStylePatch& other)
    : patch(other.patch),
      fontFamily(other.fontFamily),
      transforms(other.transforms),
      boxShadows(other.boxShadows),
      filters(other.filters) {
  rebindPointers();
}

OwnedStylePatch& OwnedStylePatch::operator=(const OwnedStylePatch& other) {
  if (this != &other) {
    patch = other.patch;
    fontFamily = other.fontFamily;
    transforms = other.transforms;
    boxShadows = other.boxShadows;
    filters = other.filters;
    rebindPointers();
  }
  return *this;
}

OwnedStylePatch::OwnedStylePatch(OwnedStylePatch&& other) noexcept
    : patch(other.patch),
      fontFamily(std::move(other.fontFamily)),
      transforms(std::move(other.transforms)),
      boxShadows(std::move(other.boxShadows)),
      filters(std::move(other.filters)) {
  rebindPointers();
}

OwnedStylePatch& OwnedStylePatch::operator=(OwnedStylePatch&& other) noexcept {
  if (this != &other) {
    patch = other.patch;
    fontFamily = std::move(other.fontFamily);
    transforms = std::move(other.transforms);
    boxShadows = std::move(other.boxShadows);
    filters = std::move(other.filters);
    rebindPointers();
  }
  return *this;
}

void OwnedStylePatch::rebindPointers() noexcept {
  patch.font_family = fontFamily.empty() ? nullptr : fontFamily.data();
  patch.font_family_len = static_cast<uint32_t>(fontFamily.size());
  patch.transforms = transforms.empty() ? nullptr : transforms.data();
  patch.transform_len = static_cast<uint32_t>(transforms.size());
  patch.box_shadows = boxShadows.empty() ? nullptr : boxShadows.data();
  patch.box_shadow_len = static_cast<uint32_t>(boxShadows.size());
  patch.filters = filters.empty() ? nullptr : filters.data();
  patch.filter_len = static_cast<uint32_t>(filters.size());
}

uint32_t classifyComponent(const char* name) {
  /* === rn-targets-states === */
  auto table = NucRnTargetRegistry::instance().snapshot();
  return NucRnTargetRegistry::classify(*table, name);
  /* === /rn-targets-states === */
}

InlineStyleMasks computeInlineStyleMasks(
    const std::string& inlineStyleKeys,
    uint32_t inlineFlags) {
  InlineStyleMasks masks{};
  if ((inlineFlags & kInlineFlagExplicitColor) != 0) {
    masks.textMask |= NUC_RN_TEXT_COLOR;
  }
  if (inlineStyleKeys.empty()) {
    return masks;
  }
  size_t start = 0;
  const size_t n = inlineStyleKeys.size();
  while (start < n) {
    size_t comma = inlineStyleKeys.find(',', start);
    if (comma == std::string::npos) {
      comma = n;
    }
    if (comma > start) {
      std::string_view key(inlineStyleKeys.data() + start, comma - start);
      mapInlineKeyToMask(key, masks);
    }
    start = comma + 1;
  }
  return masks;
}

std::string applyInlineKeysDelta(const std::string& keys, std::string_view delta) {
  std::vector<std::string_view> out;
  size_t start = 0;
  while (start < keys.size()) {
    size_t comma = keys.find(',', start);
    if (comma == std::string::npos) {
      comma = keys.size();
    }
    if (comma > start) {
      out.emplace_back(keys.data() + start, comma - start);
    }
    start = comma + 1;
  }
  // `out` views `keys`; tokens of `delta` stay valid for the call, and the result is built before return.
  start = 0;
  while (start < delta.size()) {
    size_t comma = delta.find(',', start);
    if (comma == std::string_view::npos) {
      comma = delta.size();
    }
    if (comma > start + 1) {
      const char op = delta[start];
      const std::string_view key = delta.substr(start + 1, comma - start - 1);
      auto it = std::find(out.begin(), out.end(), key);
      if (op == '+' && it == out.end()) {
        out.push_back(key);
      } else if (op == '-' && it != out.end()) {
        out.erase(it);
      }
    }
    start = comma + 1;
  }
  std::string result;
  for (const auto& key : out) {
    if (!result.empty()) {
      result.push_back(',');
    }
    result.append(key.data(), key.size());
  }
  return result;
}

void decodeFlatMapIntoAttrs(
    const std::string& encoded,
    std::vector<NucRnAttr>& outAttrs) {
  outAttrs.clear();
  if (encoded.empty()) {
    return;
  }
  size_t start = 0;
  const size_t n = encoded.size();
  while (start <= n) {
    size_t nextEntry = encoded.find(kEntrySep, start);
    const size_t end = (nextEntry == std::string::npos) ? n : nextEntry;
    if (end > start) {
      size_t sep = encoded.find(kRecordSep, start);
      if (sep != std::string::npos && sep < end && sep > start) {
        NucRnAttr attr{};
        attr.key = encoded.data() + start;
        attr.key_len = sep - start;
        attr.val = encoded.data() + sep + 1;
        attr.val_len = end - (sep + 1);
        outAttrs.push_back(attr);
      }
    }
    if (nextEntry == std::string::npos) {
      break;
    }
    start = nextEntry + 1;
  }
}

NucRnRegistry& NucRnRegistry::instance() {
  static NucRnRegistry sInstance;
  return sInstance;
}

NucRnRegistry::NucRnRegistry() {
  env_.struct_size = sizeof(NucRnEnvironment);
  env_.width = 390.0f;
  env_.height = 844.0f;
  env_.scale = 2.0f;
  env_.font_scale = 1.0f;
  ensureEngineLocked();
}

NucRnRegistry::~NucRnRegistry() {
  if (engine_ != nullptr) {
    nuc_rn_destroy(engine_);
    engine_ = nullptr;
  }
}

void NucRnRegistry::ensureEngineLocked() {
  if (engine_ == nullptr) {
    engine_ = nuc_rn_create();
  }
}

NucRnEngine* NucRnRegistry::engineLocked() {
  ensureEngineLocked();
  return engine_;
}

void NucRnRegistry::applyEnvironmentLocked() {
  ensureEngineLocked();
  env_.struct_size = sizeof(NucRnEnvironment);
  nuc_rn_set_environment(engine_, &env_);
}

void NucRnRegistry::replaySessionToEngineLocked() {
  ensureEngineLocked();
  if (envInitialized_) {
    applyEnvironmentLocked();
  }
  /* === rn-js-api === */
  if (hasColorRolesLight_) {
    nuc_rn_set_color_roles(engine_, 0u, colorRolesLight_.data(), colorRolesLight_.size());
  }
  if (hasColorRolesDark_) {
    nuc_rn_set_color_roles(engine_, 1u, colorRolesDark_.data(), colorRolesDark_.size());
  }
  if (!rootClasses_.empty()) {
    nuc_rn_set_root_classes(engine_, rootClasses_.data(), rootClasses_.size());
  }
  for (const auto& [name, val] : rootVars_) {
    nuc_rn_set_root_var(engine_, name.data(), name.size(), val.data(), val.size());
  }
  rootDirty_ = true;
  /* === /rn-js-api === */
  for (const auto& [k, v] : rootAttrs_) {
    nuc_rn_set_root_attr(engine_, k.data(), k.size(), v.data(), v.size());
  }
  if (!lastStylesheetBytes_.empty()) {
    nuc_rn_set_stylesheet(engine_, lastStylesheetBytes_.data(), lastStylesheetBytes_.size());
    sheetWatchedStates_.store(nuc_rn_sheet_watched_states(engine_), std::memory_order_release);
  } else {
    sheetWatchedStates_.store(0u, std::memory_order_release);
  }
}

void NucRnRegistry::resetForNewSession() {
  uint64_t resetSeq = 0;
  {
    std::lock_guard<std::mutex> lock(registryMutex_);
    if (engine_ != nullptr) {
      nuc_rn_destroy(engine_);
      engine_ = nullptr;
    }
#ifdef __ANDROID__
    for (auto& surface : surfaces_) revokeAndroidMountPairs(surface.second.mountPairs);
#endif
    surfaces_.clear();
    pureMetaIntern_.clear();
    classMetaTable_.clear();
    metricsRing_.clear();
    commitCounter_ = 0;
    metaVersionCounter_ = 0;
    /* === rn-js-api === */
    // JS documentElement state belongs to the JS session; clear it on reload so the new JS
    // runtime's fresh documentElement stays in sync with native (env & platform color roles stay).
    rootClasses_.clear();
    rootAttrs_.clear();
    rootVars_.clear();
    /* === /rn-js-api === */
    ensureEngineLocked();
    replaySessionToEngineLocked();
    resetSeq = NucRnMotion::instance().nextScheduleSeq();

#ifdef __ANDROID__
    preallocTargets_.clear();
    hasPendingPrealloc_.store(false, std::memory_order_release);
#endif
    {
      std::lock_guard<std::mutex> sLock(svgInvalidationMutex_);
      pendingSvgInvalidations_.clear();
    }
  }
  // Stop platform motion ticker strictly outside registryMutex_.
  NucRnMotion::instance().resetForNewSession(resetSeq);
}

std::string NucRnRegistry::fontFamilyLocked(const NucRnStylePatch& patch) const {
  std::string name(patch.font_family, patch.font_family_len);
  if (!patch.font_family_is_generic && !fontAliases_.empty()) {
    auto key = name;
    for (char& ch : key) {
      if (ch >= 'A' && ch <= 'Z') ch += 'a' - 'A';
    }
    if (auto it = fontAliases_.find(key); it != fontAliases_.end()) {
      // CSS matches slant first, then weight. Android returns a common alias for
      // all styles, while iOS uses each face's PostScript name as a cache key.
      const int slot = (patch.font_style == NUC_RN_FONT_STYLE_ITALIC ? 2 : 0) |
          (patch.font_weight > 500 ? 1 : 0);
      for (int distance = 0; distance < 4; ++distance) {
        const auto& face = it->second[slot ^ distance];
        if (!face.empty()) return face;
      }
    }
  }
  return name;
}

bool NucRnRegistry::setStylesheet(
    const uint8_t* bytes,
    size_t len,
    std::string* outError,
    FontAliases aliases) {
  if (bytes == nullptr || len == 0) {
    if (outError != nullptr) {
      *outError = "empty stylesheet payload";
    }
    return false;
  }
  std::lock_guard<std::mutex> lock(registryMutex_);
  ensureEngineLocked();
  const int32_t rc = nuc_rn_set_stylesheet(engine_, bytes, len);
  if (rc != 0) {
    if (outError != nullptr) {
      char buf[512];
      size_t n = nuc_rn_last_error(engine_, buf, sizeof(buf));
      outError->assign(buf, n);
    }
    return false;
  }
  lastStylesheetBytes_.assign(bytes, bytes + len);
  const bool aliasesChanged = fontAliases_ != aliases;
  fontAliases_ = std::move(aliases);
  /* === rn-js-api === */
  rootDirty_ = true;
  /* === /rn-js-api === */
  sheetWatchedStates_.store(nuc_rn_sheet_watched_states(engine_), std::memory_order_release);
  for (auto& [sid, surface] : surfaces_) {
    surface.fontAliasesDirty |= aliasesChanged;
    surface.engineEpoch++;
    surface.needsEngineCommit = true;
  }
  return true;
}

bool NucRnRegistry::setRootAttr(
    const std::string& key,
    const std::optional<std::string>& value) {
  if (key.empty()) {
    return false;
  }
  std::lock_guard<std::mutex> lock(registryMutex_);
  ensureEngineLocked();
  if (value.has_value()) {
    auto it = rootAttrs_.find(key);
    if (it != rootAttrs_.end() && it->second == *value) {
      return false;
    }
    rootAttrs_[key] = *value;
    nuc_rn_set_root_attr(engine_, key.data(), key.size(), value->data(), value->size());
  } else {
    auto it = rootAttrs_.find(key);
    if (it == rootAttrs_.end()) {
      return false;
    }
    rootAttrs_.erase(it);
    nuc_rn_set_root_attr(engine_, key.data(), key.size(), nullptr, 0);
  }
  /* === rn-js-api === */
  rootDirty_ = true;
  /* === /rn-js-api === */
  for (auto& [sid, surface] : surfaces_) {
    surface.engineEpoch++;
    surface.needsEngineCommit = true;
  }
  return true;
}

bool NucRnRegistry::setEnvironment(
    float width,
    float height,
    float scale,
    float fontScale,
    bool dark) {
  std::lock_guard<std::mutex> lock(registryMutex_);
  const uint8_t darkByte = dark ? 1u : 0u;
  if (envInitialized_ && env_.width == width && env_.height == height && env_.scale == scale &&
      env_.font_scale == fontScale && env_.dark == darkByte) {
    return false;
  }
  env_.width = width;
  env_.height = height;
  env_.scale = scale;
  env_.font_scale = fontScale;
  env_.dark = darkByte;
  /* === rn-js-api === */
  dark_.store(dark, std::memory_order_release);
  rootDirty_ = true;
  /* === /rn-js-api === */
  envInitialized_ = true;
  applyEnvironmentLocked();
  for (auto& [sid, surface] : surfaces_) {
    surface.engineEpoch++;
    surface.needsEngineCommit = true;
  }
  return true;
}

bool NucRnRegistry::setSafeAreaInsets(float top, float right, float bottom, float left) {
  std::lock_guard<std::mutex> lock(registryMutex_);
  if (envInitialized_ && env_.safe_area_top == top && env_.safe_area_right == right &&
      env_.safe_area_bottom == bottom && env_.safe_area_left == left) {
    return false;
  }
  env_.safe_area_top = top;
  env_.safe_area_right = right;
  env_.safe_area_bottom = bottom;
  env_.safe_area_left = left;
  /* === rn-js-api === */
  rootDirty_ = true;
  /* === /rn-js-api === */
  envInitialized_ = true;
  applyEnvironmentLocked();
  for (auto& [sid, surface] : surfaces_) {
    surface.engineEpoch++;
    surface.needsEngineCommit = true;
  }
  return true;
}

SharedNodeMeta NucRnRegistry::internPureMetaLocked(
    std::string_view className,
    uint32_t inlineFlags) {
  const PureMetaInternView internView{
      .className = className,
      .inlineFlags = inlineFlags,
  };
  auto internIt = pureMetaIntern_.find(internView);
  if (internIt != pureMetaIntern_.end()) {
    return internIt->second;
  }
  NodeMeta fresh{};
  fresh.className = std::string(className);
  fresh.inlineFlags = inlineFlags;
  fresh.inlineMasks = computeInlineStyleMasks(fresh.inlineStyleKeys, inlineFlags);
  fresh.version = ++metaVersionCounter_;
  SharedNodeMeta sharedMeta = std::make_shared<const NodeMeta>(std::move(fresh));
  if (pureMetaIntern_.size() < kMaxPureMetaInternEntries) {
    pureMetaIntern_.emplace(
        PureMetaInternKey{.className = sharedMeta->className, .inlineFlags = inlineFlags},
        sharedMeta);
  }
  return sharedMeta;
}

void NucRnRegistry::onSetNodeMeta(
    Tag tag,
    SurfaceId surfaceId,
    uint64_t jsRevision,
    const std::shared_ptr<const ShadowNode>& shadowNode,
    const std::optional<std::string>& className,
    const std::optional<std::string>& attrsEncoded,
    const std::optional<std::string>& inlineVarsEncoded,
    int32_t inlineFlags,
    const std::optional<std::string>& inlineStyleKeys) {
  if (shadowNode) {
    tag = shadowNode->getTag();
    surfaceId = shadowNode->getSurfaceId();
  }
  if (tag <= 0) {
    return;
  }

  std::lock_guard<std::mutex> lock(registryMutex_);
  auto& surface = surfaces_[surfaceId];
  onSetNodeMetaLocked(
      surface,
      tag,
      jsRevision,
      shadowNode,
      className,
      attrsEncoded,
      inlineVarsEncoded,
      inlineFlags,
      inlineStyleKeys);
}

void NucRnRegistry::onSetNodeMetaLocked(
    SurfaceState& surface,
    Tag tag,
    uint64_t jsRevision,
    const std::shared_ptr<const ShadowNode>& shadowNode,
    const std::optional<std::string>& className,
    const std::optional<std::string>& attrsEncoded,
    const std::optional<std::string>& inlineVarsEncoded,
    int32_t inlineFlags,
    const std::optional<std::string>& inlineStyleKeys) {
  // Start from live latest JS meta (or committed node meta) so partial updates preserve unchanged
  // fields without inheriting stale state from expired speculative renders.
  auto latestIt = surface.latestJsMetaByTag.find(tag);
  auto committedIt = surface.committedNodes.find(tag);
  const bool latestValid =
      (latestIt != surface.latestJsMetaByTag.end()) &&
      (!latestIt->second.hasShadowNode || !latestIt->second.nodeWeak.expired());

  SharedNodeMeta sharedMeta;
  const bool isPureFreshCreate =
      !latestValid &&
      committedIt == surface.committedNodes.end() &&
      latestIt == surface.latestJsMetaByTag.end() &&
      !attrsEncoded.has_value() &&
      !inlineVarsEncoded.has_value() &&
      !inlineStyleKeys.has_value() &&
      inlineFlags >= 0;

  if (isPureFreshCreate) {
    sharedMeta = internPureMetaLocked(
        className.has_value() ? std::string_view(*className) : std::string_view{},
        static_cast<uint32_t>(inlineFlags));
  } else {
    NodeMeta merged{};
    bool hadMeta = true;
    if (latestValid && latestIt->second.meta) {
      merged = *latestIt->second.meta;
    } else if (committedIt != surface.committedNodes.end() && committedIt->second.meta) {
      merged = *committedIt->second.meta;
    } else if (latestIt != surface.latestJsMetaByTag.end() && latestIt->second.meta) {
      merged = *latestIt->second.meta;
    } else {
      hadMeta = false;
    }

    // A change to keys derived from Fabric props (a node that `@nucss/rn-lite`'s JSX runtime did not see)
    // never touches keys the JSX runtime sent, accepts deltas on nodes without JSX-authored inline style
    // (including committed nodes holding `emptyNodeMeta()`), and drops standalone no-op changes without a
    // new metadata revision.
    const bool isKeysDelta = inlineStyleKeys.has_value() && !inlineStyleKeys->empty() &&
        (*inlineStyleKeys)[0] == kInlineKeysDeltaPrefix;
    const bool deltaAlone = !className.has_value() && !attrsEncoded.has_value() &&
        !inlineVarsEncoded.has_value() && inlineFlags < 0;
    if (isKeysDelta) {
      const bool hasJsxAuthoredInlineStyle =
          hadMeta && (merged.inlineFlags & kInlineFlagDerivedInlineKeys) == 0 &&
          (!merged.inlineStyleKeys.empty() ||
           (merged.inlineFlags & kInlineFlagHasInlineStyle) != 0);
      if (hasJsxAuthoredInlineStyle) {
        if (deltaAlone) {
          return;
        }
      } else {
        std::string nextKeys =
            applyInlineKeysDelta(merged.inlineStyleKeys, std::string_view(*inlineStyleKeys).substr(1));
        if ((!hadMeta && nextKeys.empty()) || (hadMeta && nextKeys == merged.inlineStyleKeys)) {
          if (deltaAlone) {
            return;
          }
        } else {
          merged.inlineStyleKeys = std::move(nextKeys);
          if (merged.inlineStyleKeys.empty()) {
            merged.inlineFlags &= ~(kInlineFlagDerivedInlineKeys | kInlineFlagHasInlineStyle);
          } else {
            merged.inlineFlags |= kInlineFlagDerivedInlineKeys | kInlineFlagHasInlineStyle;
          }
        }
      }
    }

    if (className.has_value()) {
      merged.className = *className;
    }
    if (attrsEncoded.has_value()) {
      merged.attrsEncoded = *attrsEncoded;
    }
    if (inlineVarsEncoded.has_value()) {
      merged.inlineVarsEncoded = *inlineVarsEncoded;
    }
    if (inlineFlags >= 0) {
      merged.inlineFlags = static_cast<uint32_t>(inlineFlags);
    } else {
      // Pristine create-payload classification is valid only for the initial createNode revision;
      // any subsequent partial update (cloneNodeWithNewProps) must clear pristine bits so a
      // pre-commit clone carrying extra host props (e.g. testID) can never hit mountPropsCache.
      merged.inlineFlags &=
          ~(kInlineFlagPristinePure | kInlineFlagPristineDefaultText |
            kInlineFlagPristineTextSigMask);
    }
    if (inlineStyleKeys.has_value() && !isKeysDelta) {
      merged.inlineStyleKeys = *inlineStyleKeys;
      if (inlineFlags < 0) {
        merged.inlineFlags &= ~kInlineFlagDerivedInlineKeys;
      }
    }

    if (merged.attrsEncoded.empty() && merged.inlineVarsEncoded.empty() &&
        merged.inlineStyleKeys.empty()) {
      sharedMeta = internPureMetaLocked(merged.className, merged.inlineFlags);
    } else {
      merged.inlineMasks = computeInlineStyleMasks(merged.inlineStyleKeys, merged.inlineFlags);
      merged.version = ++metaVersionCounter_;
      sharedMeta = std::make_shared<const NodeMeta>(std::move(merged));
    }
  }

  surface.latestJsMetaByTag[tag] = LatestJsMetaEntry{
      .nodeWeak = shadowNode,
      .hasShadowNode = (shadowNode != nullptr),
      .meta = sharedMeta,
  };

  if (shadowNode) {
    surface.pendingMeta.record(
        tag,
        shadowNode,
        shadowNode->getProps(),
        jsRevision,
        std::move(sharedMeta),
        surface.pendingMetaSweepIterations);
  }
}

bool NucRnRegistry::onSetNodeMetaBatch(
    size_t expectedBaseClassId,
    bool replaceTable,
    const std::vector<std::string>& newClasses,
    std::vector<FastNodeMetaBatchItem>&& items) {
  std::lock_guard<std::mutex> lock(registryMutex_);

  const size_t maxValidClassId = replaceTable
      ? newClasses.size()
      : (expectedBaseClassId + newClasses.size());
  if (replaceTable) {
    if (newClasses.size() > ClassMetaTable<SharedNodeMeta>::kMaxClasses) {
      return false;
    }
  } else if (!classMetaTable_.canAppend(expectedBaseClassId, newClasses.size())) {
    return false;
  }
  for (const auto& item : items) {
    if (item.classId > maxValidClassId) {
      return false;
    }
  }
  const bool updatedTable = replaceTable
      ? classMetaTable_.replaceClasses(newClasses)
      : classMetaTable_.appendClasses(expectedBaseClassId, newClasses);
  if (!updatedTable) {
    return false;
  }
  if (items.empty()) {
    return true;
  }

  SurfaceId cachedSid = -1;
  SurfaceState* cachedSurface = nullptr;
  const size_t totalItems = items.size();

  for (size_t i = 0; i < totalItems; ++i) {
    auto& item = items[i];
    Tag tag = item.tag;
    SurfaceId sid = item.surfaceId;
    if (item.shadowNode) {
      tag = item.shadowNode->getTag();
      sid = item.shadowNode->getSurfaceId();
    }
    if (tag <= 0) {
      continue;
    }

    if (cachedSurface == nullptr || cachedSid != sid) {
      cachedSid = sid;
      cachedSurface = &surfaces_[sid];
      const size_t remaining = totalItems - i;
      cachedSurface->pendingMeta.prepareForBatch(
          remaining, cachedSurface->pendingMetaSweepIterations);
      cachedSurface->latestJsMetaByTag.reserve(
          cachedSurface->latestJsMetaByTag.size() + remaining);
    }
    SurfaceState& surface = *cachedSurface;

    const bool noCommitted =
        surface.committedNodes.empty() ||
        surface.committedNodes.find(tag) == surface.committedNodes.end();
    if (item.inlineFlags >= 0 && noCommitted) {
      auto [lIt, inserted] = surface.latestJsMetaByTag.try_emplace(tag);
      if (inserted) {
        const uint32_t flags = static_cast<uint32_t>(item.inlineFlags);
        SharedNodeMeta sharedMeta = classMetaTable_.resolveOrInsert(
            item.classId,
            flags,
            [this](std::string_view cls, uint32_t f) {
              return internPureMetaLocked(cls, f);
            });
        lIt->second = LatestJsMetaEntry{
            .nodeWeak = item.shadowNode,
            .hasShadowNode = (item.shadowNode != nullptr),
            .meta = sharedMeta,
        };
        if (item.shadowNode) {
          surface.pendingMeta.record(
              tag,
              item.shadowNode,
              item.shadowNode->getProps(),
              item.jsRevision,
              std::move(sharedMeta),
              surface.pendingMetaSweepIterations);
        }
        continue;
      }
    }

    // Fallback when `tag` already exists in committedNodes/latestJsMetaByTag or `inlineFlags < 0`:
    // reuse exact merge semantics of `onSetNodeMetaLocked`.
    std::optional<std::string> clsOpt;
    if (item.classId > 0) {
      const std::string_view sv = classMetaTable_.className(item.classId);
      clsOpt.emplace(sv.data(), sv.size());
    }
    onSetNodeMetaLocked(
        surface,
        tag,
        item.jsRevision,
        item.shadowNode,
        clsOpt,
        std::nullopt,
        std::nullopt,
        item.inlineFlags,
        std::nullopt);
  }
  return true;
}

void NucRnRegistry::upsertNodeInEngineLocked(
    SurfaceId surfaceId,
    Tag tag,
    const CommittedNodeState& node,
    bool freshInsert) {
  const SurfaceState* surface = nullptr;
  if (surfaces_.size() == 1) {
    auto it = surfaces_.begin();
    if (it->first == surfaceId) {
      surface = &it->second;
    }
  } else {
    auto surfIt = surfaces_.find(surfaceId);
    if (surfIt != surfaces_.end()) {
      surface = &surfIt->second;
    }
  }
  upsertNodeInEngineWithSurfaceLocked(surfaceId, surface, tag, node, freshInsert);
}

void NucRnRegistry::upsertNodeInEngineWithSurfaceLocked(
    SurfaceId surfaceId,
    const SurfaceState* surface,
    Tag tag,
    const CommittedNodeState& node,
    bool freshInsert) {
  const NodeMeta& meta = node.meta ? *node.meta : *emptyNodeMeta();
  auto* eng = engineLocked();

  if (meta.attrsEncoded.empty() && meta.inlineVarsEncoded.empty()) {
    nuc_rn_upsert_node(
        eng,
        surfaceId,
        tag,
        node.parent,
        node.componentKind,
        meta.className.empty() ? nullptr : meta.className.data(),
        meta.className.size(),
        nullptr,
        0,
        nullptr,
        0);
  } else {
    std::vector<NucRnAttr> attrs;
    std::vector<NucRnAttr> vars;
    if (!meta.attrsEncoded.empty()) {
      decodeFlatMapIntoAttrs(meta.attrsEncoded, attrs);
    }
    if (!meta.inlineVarsEncoded.empty()) {
      decodeFlatMapIntoAttrs(meta.inlineVarsEncoded, vars);
    }
    nuc_rn_upsert_node(
        eng,
        surfaceId,
        tag,
        node.parent,
        node.componentKind,
        meta.className.empty() ? nullptr : meta.className.data(),
        meta.className.size(),
        attrs.empty() ? nullptr : attrs.data(),
        attrs.size(),
        vars.empty() ? nullptr : vars.data(),
        vars.size());
  }

  if (surface != nullptr && !surface->motionEventMasks.empty()) {
    auto evIt = surface->motionEventMasks.find(tag);
    if (evIt != surface->motionEventMasks.end() && evIt->second.mask != 0) {
      nuc_rn_node_set_motion_events(eng, surfaceId, tag, evIt->second.mask);
    }
  }
#ifdef NUC_RN_FULL
  if ((nuc_rn_capabilities() & NUC_RN_CAP_FULL) != 0u && (node.hasInlineLayout || !freshInsert)) {
    nuc_rn_set_inline_layout(
        eng, surfaceId, tag, node.hasInlineLayout ? &node.inlineLayout : nullptr);
  }
#else
  (void)freshInsert;
#endif
}

void NucRnRegistry::rollbackCommitEngineOpsLocked(
    SurfaceId surfaceId,
    SurfaceState& surface,
    PendingCommitState& commit) {
  if (!commit.activeInEngine) {
    return;
  }
  auto* eng = engineLocked();
  struct EngineRollback {
    NucRnRegistry& reg;
    NucRnEngine* eng;
    SurfaceId surfaceId;
    SurfaceState& surface;

    void removeNode(Tag tag) { nuc_rn_remove_node(eng, surfaceId, tag); }
    void upsertNode(Tag tag, const CommittedNodeState& state) {
      reg.upsertNodeInEngineWithSurfaceLocked(surfaceId, &surface, tag, state);
    }
    void restoreRemovedStateBits(Tag tag, uint32_t bits) {
      surface.stateBits[tag] = bits;
      nuc_rn_set_state(eng, surfaceId, tag, bits);
    }
    // Restores only JSX-managed state bits (DISABLED | CHECKED | INVALID) so concurrent
    // ACTIVE / FOCUS / HOVER updates that arrived while the commit was in flight are preserved.
    void restoreJsxStateBits(Tag tag, uint32_t jsxBits) {
      uint32_t curBits = 0;
      auto curIt = surface.stateBits.find(tag);
      if (curIt != surface.stateBits.end()) {
        curBits = curIt->second;
      }
      const uint32_t restoredBits =
          (curBits & ~kJsxManagedStateMask) | (jsxBits & kJsxManagedStateMask);
      reg.setNodeStateLocked(surfaceId, tag, restoredBits, /*bumpEngineEpoch=*/false);
    }
    void restoreInlineLayout(Tag tag, const CommittedNodeState& state) {
#ifdef NUC_RN_FULL
      if ((nuc_rn_capabilities() & NUC_RN_CAP_FULL) != 0u) {
        nuc_rn_set_inline_layout(
            eng, surfaceId, tag, state.hasInlineLayout ? &state.inlineLayout : nullptr);
      }
#else
      (void)tag;
      (void)state;
#endif
    }
    void setChildren(Tag tag, const SharedTagList& children) {
      const auto& kids = children ? *children : *emptyChildrenList();
      nuc_rn_set_children(eng, surfaceId, tag, kids.empty() ? nullptr : kids.data(), kids.size());
    }
  };
  EngineRollback rollback{*this, eng, surfaceId, surface};
  rollbackEngineUndoOps(commit.undoOps, rollback);

  // Restore transactional motion state (NodeMotion, HAS_MOTION, and resolved targets)
  // without cancelling live transitions/animations or arming skip_next_transition.
  if (commit.motionTxnId != 0) {
    nuc_rn_motion_rollback_txn(eng, commit.motionTxnId);
    commit.motionTxnId = 0;
  }

  for (Tag t : commit.emittedPatchTags) {
    surface.pendingReapplyTags.insert(t);
  }
#ifdef NUC_RN_FULL
  for (const auto& [ackTag, _rev] : commit.stagedMotionAcks) {
    surface.pendingReapplyTags.insert(ackTag);
  }
  // emittedLayoutDirtyTags are only cleared by clearIfGenMatches() on finalize,
  // so a rolled-back commit already leaves them pending in pendingLayoutDirtyTags.
#endif
  commit.activeInEngine = false;
  surface.needsEngineCommit = true;
}

void NucRnRegistry::replayCommitEngineOpsLocked(
    SurfaceId surfaceId,
    SurfaceState& surface,
    const PendingCommitState& commit) {
  auto* eng = engineLocked();
  for (Tag removedTag : commit.removedTags) {
    nuc_rn_remove_node(eng, surfaceId, removedTag);
  }
  for (Tag upsertedTag : commit.upsertedTags) {
    auto it = commit.stagedNodes.find(upsertedTag);
    if (it != commit.stagedNodes.end()) {
      upsertNodeInEngineWithSurfaceLocked(surfaceId, &surface, upsertedTag, it->second);
    }
  }
#ifdef NUC_RN_FULL
  if ((nuc_rn_capabilities() & NUC_RN_CAP_FULL) != 0u) {
    for (Tag ilTag : commit.inlineLayoutChangedTags) {
      auto it = commit.stagedNodes.find(ilTag);
      if (it != commit.stagedNodes.end()) {
        nuc_rn_set_inline_layout(
            eng,
            surfaceId,
            ilTag,
            it->second.hasInlineLayout ? &it->second.inlineLayout : nullptr);
      }
    }
  }
#endif
  for (Tag parentTag : commit.childrenChangedTags) {
    auto it = commit.stagedNodes.find(parentTag);
    if (it != commit.stagedNodes.end()) {
      const auto& kids = it->second.children ? *it->second.children : *emptyChildrenList();
      nuc_rn_set_children(
          eng,
          surfaceId,
          parentTag,
          kids.empty() ? nullptr : kids.data(),
          kids.size());
    }
  }
  for (const auto& [tag, wantJsxBits] : commit.jsxStateChanges) {
    uint32_t curBits = 0;
    auto curIt = surface.stateBits.find(tag);
    if (curIt != surface.stateBits.end()) {
      curBits = curIt->second;
    }
    const uint32_t nextBits =
        (curBits & ~kJsxManagedStateMask) | (wantJsxBits & kJsxManagedStateMask);
    setNodeStateLocked(surfaceId, tag, nextBits, /*bumpEngineEpoch=*/false);
  }

  // Sync Rust resolved cache to the replayed winning commit. If external state/theme changed
  // while this commit was in flight, capture any newly dirtied tags into pendingReapplyTags.
  nuc_rn_set_now_ms(eng, NucRnMotion::nowMs());
  if (surface.engineEpoch != commit.engineEpoch) {
    auto collectTagCb = [](const NucRnStylePatch* patch, void* ctx) {
      if (patch != nullptr && ctx != nullptr) {
        static_cast<std::unordered_set<Tag>*>(ctx)->insert(patch->tag);
      }
    };
    nuc_rn_commit(eng, surfaceId, collectTagCb, &surface.pendingReapplyTags);
    surface.needsEngineCommit = true;
  } else {
    nuc_rn_commit(eng, surfaceId, nullptr, nullptr);
  }
#ifdef NUC_RN_FULL
  for (Tag tag : commit.dirtyForeignTags) {
    nuc_rn_mark_layout_dirty(eng, surfaceId, tag);
  }
#endif
  /* === rn-js-api === */
  rootDirty_ = false;
  /* === /rn-js-api === */
}

void NucRnRegistry::pruneExpiredInFlightLocked(SurfaceId surfaceId, SurfaceState& surface) {
  const auto now = std::chrono::steady_clock::now();
  constexpr auto kAwaitingDidCommitTimeout = std::chrono::seconds(2);
  for (auto it = surface.inFlightCommits.begin(); it != surface.inFlightCommits.end();) {
    auto& entry = *it;
    const bool protectedByDidCommit =
        entry && entry->awaitingDidCommit &&
        (now - entry->willCommitTime) < kAwaitingDidCommitTimeout;
    if (!entry || (entry->resultRoot.expired() && !protectedByDidCommit)) {
      if (entry && entry->activeInEngine) {
        rollbackCommitEngineOpsLocked(surfaceId, surface, *entry);
      } else if (entry) {
        for (Tag t : entry->emittedPatchTags) {
          surface.pendingReapplyTags.insert(t);
        }
#ifdef NUC_RN_FULL
        for (const auto& [ackTag, _rev] : entry->stagedMotionAcks) {
          surface.pendingReapplyTags.insert(ackTag);
        }
        // emittedLayoutDirtyTags remain in pendingLayoutDirtyTags until finalized.
#endif
      }
      it = surface.inFlightCommits.erase(it);
    } else {
      ++it;
    }
  }
}

bool NucRnRegistry::finalizePendingCommitLocked(
    SurfaceId surfaceId,
    SurfaceState& surface,
    size_t inFlightIdx,
    std::vector<Tag>& outSvgInvalidations,
    std::vector<Tag>* outRemovedMotionTags) {
  if (inFlightIdx >= surface.inFlightCommits.size()) {
    return false;
  }
  auto pending = std::move(surface.inFlightCommits[inFlightIdx]);
  surface.inFlightCommits.erase(surface.inFlightCommits.begin() + static_cast<ptrdiff_t>(inFlightIdx));

  // Roll back any competing speculative commit that currently owns NucRnEngine's live state.
  for (auto& other : surface.inFlightCommits) {
    if (!other) {
      continue;
    }
    if (other->activeInEngine) {
      rollbackCommitEngineOpsLocked(surfaceId, surface, *other);
    } else if (surface.engineEpoch != pending->engineEpoch) {
      for (Tag t : other->emittedPatchTags) {
        surface.pendingReapplyTags.insert(t);
      }
    }
  }
  // All remaining competing commits were based on an earlier revision and cannot win Fabric.
  surface.inFlightCommits.clear();

  if (!pending->activeInEngine) {
    if (pending->motionTxnId != 0) {
      nuc_rn_motion_commit_txn(engineLocked(), pending->motionTxnId);
      pending->motionTxnId = 0;
    }
    replayCommitEngineOpsLocked(surfaceId, surface, *pending);
  } else if (pending->motionTxnId != 0) {
    nuc_rn_motion_commit_txn(engineLocked(), pending->motionTxnId);
    pending->motionTxnId = 0;
  }

#ifdef NUC_RN_FULL
  if (!pending->stagedMotionAcks.empty() &&
      (nuc_rn_capabilities() & NUC_RN_CAP_FULL) != 0u) {
    NucRnEngine* eng = engineLocked();
    for (const auto& [ackTag, ackRev] : pending->stagedMotionAcks) {
      nuc_rn_ack_motion(eng, surfaceId, ackTag, ackRev);
    }
  }
#endif

  // Commit staged nodes and clear consumed/matching speculative entries from latestJsMetaByTag
  // (committedNodes is the authoritative store once committed, avoiding 2x mirror churn).
  // Live speculative entries with a different version (e.g. a newer concurrent render N3 created
  // before N2 finalized) are intentionally kept alive until they commit or expire.
  if (!pending->newNodeTags.empty()) {
    surface.committedNodes.reserve(surface.committedNodes.size() + pending->newNodeTags.size());
  }
  bool hasLatestJsMeta = !surface.latestJsMetaByTag.empty();
  const bool hasMotionEventMasks = !surface.motionEventMasks.empty();
  for (auto& [tag, state] : pending->stagedNodes) {
    if (hasLatestJsMeta) {
      auto lIt = surface.latestJsMetaByTag.find(tag);
      if (lIt != surface.latestJsMetaByTag.end() &&
          (lIt->second.meta == state.meta ||
           (lIt->second.meta && state.meta && lIt->second.meta->version == state.meta->version) ||
           (lIt->second.hasShadowNode && lIt->second.nodeWeak.expired()))) {
        surface.latestJsMetaByTag.erase(lIt);
        if (surface.latestJsMetaByTag.empty()) {
          hasLatestJsMeta = false;
        }
      }
    }
    if (hasMotionEventMasks) {
      auto mIt = surface.motionEventMasks.find(tag);
      if (mIt != surface.motionEventMasks.end()) {
        mIt->second.nodeWeak.reset();
        mIt->second.hasShadowNode = false;
      }
    }
    surface.committedNodes.insert_or_assign(tag, std::move(state));
  }
#ifdef __ANDROID__
  commitSvgColors(surface.svgReactColors, pending->stagedSvgColors);
#endif

  /* === rn-targets-states === */
  if (pending->pointerPromotionUpdated) {
    surface.pointerAutoOverrideTags = std::move(pending->stagedPointerAutoOverrideTags);
    surface.pointerBoxNonePromotedTags = std::move(pending->stagedPointerBoxNonePromotedTags);
  }
  /* === /rn-targets-states === */

  // Finalize removals across all per-surface tables (Req #2: 0 leaks).
  if (!pending->removedTags.empty()) {
    const bool hasLatest = !surface.latestJsMetaByTag.empty();
    const bool hasStateBits = !surface.stateBits.empty();
    const bool hasActive = !surface.activeTags.empty();
    /* === rn-targets-states === */
    const bool hasHovered = !surface.hoveredTags.empty();
    const bool hasPointerAuto = !surface.pointerAutoOverrideTags.empty();
    const bool hasPointerBoxNone = !surface.pointerBoxNonePromotedTags.empty();
    /* === /rn-targets-states === */
    const bool hasPendingReapply = !surface.pendingReapplyTags.empty();
#ifdef NUC_RN_FULL
    const bool hasPendingLayoutDirty = !surface.pendingLayoutDirtyTags.tags.empty();
    const bool hasReentrant = (surface.reentrantTracker.size() != 0);
#endif
    const bool hasMotionMasks = !surface.motionEventMasks.empty();
    for (Tag removedTag : pending->removedTags) {
      surface.committedNodes.erase(removedTag);
#ifdef __ANDROID__
      if (!surface.svgReactColors.empty()) surface.svgReactColors.erase(removedTag);
#endif
      if (hasLatest) {
        surface.latestJsMetaByTag.erase(removedTag);
      }
      if (hasStateBits) {
        surface.stateBits.erase(removedTag);
      }
      if (hasActive) {
        surface.activeTags.erase(removedTag);
      }
      /* === rn-targets-states === */
      if (hasHovered) {
        surface.hoveredTags.erase(removedTag);
      }
      if (hasPointerAuto) {
        surface.pointerAutoOverrideTags.erase(removedTag);
      }
      if (hasPointerBoxNone) {
        surface.pointerBoxNonePromotedTags.erase(removedTag);
      }
      /* === /rn-targets-states === */
      if (hasPendingReapply) {
        surface.pendingReapplyTags.erase(removedTag);
      }
#ifdef NUC_RN_FULL
      if (hasPendingLayoutDirty) {
        surface.pendingLayoutDirtyTags.eraseTag(removedTag);
      }
      if (hasReentrant) {
        surface.reentrantTracker.onNodeRemoved(removedTag);
      }
#endif
      if (hasMotionMasks && surface.motionEventMasks.erase(removedTag) > 0 &&
          outRemovedMotionTags != nullptr) {
        outRemovedMotionTags->push_back(removedTag);
      }
      if (surface.focusedTag == removedTag) {
        surface.focusedTag = 0;
      }
    }
  }

  // Clear pendingReapplyTags that this winning commit already handled under the current epoch.
  if (surface.engineEpoch == pending->engineEpoch) {
    surface.fontAliasesDirty = false;
    if (!surface.pendingReapplyTags.empty()) {
      for (Tag t : pending->emittedPatchTags) {
        surface.pendingReapplyTags.erase(t);
      }
      if (!surface.pendingReapplyTags.empty()) {
        for (const auto& [tag, _] : pending->stagedNodes) {
          surface.pendingReapplyTags.erase(tag);
        }
      }
    }
#ifdef NUC_RN_FULL
    if (!pending->emittedLayoutDirtyTags.empty() && !surface.pendingLayoutDirtyTags.tags.empty()) {
      surface.pendingLayoutDirtyTags.clearIfGenMatches(pending->emittedLayoutDirtyTags);
    }
#endif
  }

  // Consume matched pending B1 metadata entries and sweep expired speculative entries.
  surface.pendingMeta.consume(pending->consumedPendingMeta);

  // Sweep expired speculative latestJsMetaByTag entries that never committed.
  if (!surface.latestJsMetaByTag.empty()) {
    for (auto it = surface.latestJsMetaByTag.begin(); it != surface.latestJsMetaByTag.end();) {
      if (it->second.hasShadowNode && it->second.nodeWeak.expired() &&
          surface.committedNodes.find(it->first) == surface.committedNodes.end()) {
        it = surface.latestJsMetaByTag.erase(it);
      } else {
        ++it;
      }
    }
  }

  // Sweep expired speculative motionEventMasks entries from discarded concurrent renders
  // and emit kind=0 cleanup notifications to JS so handlersBySurface never leaks.
  if (!surface.motionEventMasks.empty()) {
    for (auto it = surface.motionEventMasks.begin(); it != surface.motionEventMasks.end();) {
      if (it->second.hasShadowNode && it->second.nodeWeak.expired() &&
          surface.committedNodes.find(it->first) == surface.committedNodes.end()) {
        if (outRemovedMotionTags != nullptr) {
          outRemovedMotionTags->push_back(it->first);
        }
        it = surface.motionEventMasks.erase(it);
      } else {
        ++it;
      }
    }
  }

  // Reclaim oversized hash-table bucket arrays after bulk unmounts so peak memory returns to baseline.
  if (pending->removedTags.size() >= 256) {
    auto shrinkMap = [](auto& map) {
      const size_t sz = map.size();
      const size_t threshold = sz * 8 > 128 ? sz * 8 : 128;
      if (map.bucket_count() > threshold) {
        map.rehash(sz * 2 > 16 ? sz * 2 : 16);
      }
    };
    shrinkMap(surface.committedNodes);
    shrinkMap(surface.latestJsMetaByTag);
    surface.pendingMeta.shrinkNodeBuckets();
  }

#ifdef __ANDROID__
  publishPreallocPatches(surface, *pending);
  if (!surface.waitingPrealloc.empty()) {
    notePreallocLocked(surfaceId, surface);
  }
#endif

  outSvgInvalidations = std::move(pending->stagedSvgInvalidations);

  /* === rn-js-api === */
  // Notify JS element-scoped `useCSSVariable` hooks when nodes or resolved styles changed.
  // Lock ordering: registryMutex_ -> invokerMutex_ (leaf, released before noexcept invokeAsync).
  if (!pending->upsertedTags.empty() || !pending->removedTags.empty() ||
      !pending->emittedPatchTags.empty()) {
    NucRnValues::instance().notifyTreeChanged();
  }
  /* === /rn-js-api === */
#ifdef NUC_RN_FULL
  return pending->layoutFollowUp.finalize(surface, [&](Tag tag) {
    nuc_rn_mark_layout_dirty(engineLocked(), surfaceId, tag);
  });
#else
  return false;
#endif
}

bool NucRnRegistry::setNodeStateLocked(
    SurfaceId surfaceId,
    Tag tag,
    uint32_t stateBits,
    bool bumpEngineEpoch) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  uint32_t prev = 0;
  auto it = surface.stateBits.find(tag);
  if (it != surface.stateBits.end()) {
    prev = it->second;
  }
  if (prev == stateBits) {
    return false;
  }
  if (stateBits == 0) {
    surface.stateBits.erase(tag);
  } else {
    surface.stateBits[tag] = stateBits;
  }
  if ((stateBits & NUC_RN_STATE_ACTIVE) != 0) {
    surface.activeTags.insert(tag);
  } else {
    surface.activeTags.erase(tag);
  }
  /* === rn-targets-states === */
  if ((stateBits & NUC_RN_STATE_HOVER) != 0) {
    surface.hoveredTags.insert(tag);
  } else {
    surface.hoveredTags.erase(tag);
  }
  /* === /rn-targets-states === */
  if ((stateBits & NUC_RN_STATE_FOCUS) != 0) {
    surface.focusedTag = tag;
  } else if (surface.focusedTag == tag) {
    surface.focusedTag = 0;
  }

  const int32_t changed = nuc_rn_set_state(engineLocked(), surfaceId, tag, stateBits);
  if (changed != 0) {
    if (bumpEngineEpoch) {
      surface.engineEpoch++;
    }
    surface.needsEngineCommit = true;
    return true;
  }
  return false;
}

bool NucRnRegistry::setActivePathLocked(SurfaceId surfaceId, Tag leafTag, bool active) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  bool anyChanged = false;
  Tag cur = leafTag;
  int guard = 0;
  while (cur > 0 && guard < 256) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(cur);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits =
        active ? (bits | NUC_RN_STATE_ACTIVE) : (bits & ~NUC_RN_STATE_ACTIVE);
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, cur, nextBits)) {
        anyChanged = true;
      }
    }
    auto mirIt = surface.committedNodes.find(cur);
    if (mirIt == surface.committedNodes.end()) {
      break;
    }
    cur = mirIt->second.parent;
    guard++;
  }
  return anyChanged;
}

bool NucRnRegistry::setActiveTagsLocked(SurfaceId surfaceId, const std::vector<Tag>& activeTags) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  std::unordered_set<Tag> nextSet;
  nextSet.reserve(activeTags.size());
  for (Tag t : activeTags) {
    if (t > 0) {
      nextSet.insert(t);
    }
  }

  bool anyChanged = false;

  // Clear previously active tags not in nextSet.
  std::vector<Tag> toClear;
  for (Tag oldTag : surface.activeTags) {
    if (nextSet.find(oldTag) == nextSet.end()) {
      toClear.push_back(oldTag);
    }
  }
  for (Tag t : toClear) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(t);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits = bits & ~NUC_RN_STATE_ACTIVE;
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, t, nextBits)) {
        anyChanged = true;
      }
    } else {
      surface.activeTags.erase(t);
    }
  }

  // Activate newly pressed tags.
  for (Tag t : nextSet) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(t);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits = bits | NUC_RN_STATE_ACTIVE;
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, t, nextBits)) {
        anyChanged = true;
      }
    }
  }
  return anyChanged;
}

bool NucRnRegistry::clearActiveSurfaceLocked(SurfaceId surfaceId) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  if (surface.activeTags.empty()) {
    return false;
  }
  std::vector<Tag> toClear(surface.activeTags.begin(), surface.activeTags.end());
  bool anyChanged = false;
  for (Tag t : toClear) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(t);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits = bits & ~NUC_RN_STATE_ACTIVE;
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, t, nextBits)) {
        anyChanged = true;
      }
    }
  }
  surface.activeTags.clear();
  return anyChanged;
}

bool NucRnRegistry::setFocusedNodeLocked(SurfaceId surfaceId, Tag oldTag, Tag newTag) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  bool anyChanged = false;

  const Tag prevFocused = (oldTag > 0) ? oldTag : surface.focusedTag;
  if (prevFocused > 0 && prevFocused != newTag) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(prevFocused);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits = bits & ~NUC_RN_STATE_FOCUS;
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, prevFocused, nextBits)) {
        anyChanged = true;
      }
    }
    if (surface.focusedTag == prevFocused) {
      surface.focusedTag = 0;
    }
  }

  if (newTag > 0) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(newTag);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits = bits | NUC_RN_STATE_FOCUS;
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, newTag, nextBits)) {
        anyChanged = true;
      }
    }
    surface.focusedTag = newTag;
  }
  return anyChanged;
}

/* === rn-targets-states === */
bool NucRnRegistry::setHoverPathLocked(SurfaceId surfaceId, Tag leafTag, bool hovered) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  if (!hovered) {
    // W3C pointerLeave targets the leaving node (and any hovered descendants) without clearing
    // still-hovered ancestors so moving child -> parent does not flicker `:hover` on the parent.
    if (surface.hoveredTags.empty()) {
      return false;
    }
    std::vector<Tag> toClear;
    for (Tag hoveredTag : surface.hoveredTags) {
      Tag cur = hoveredTag;
      int guard = 0;
      while (cur > 0 && guard < 256) {
        if (cur == leafTag) {
          toClear.push_back(hoveredTag);
          break;
        }
        auto mirIt = surface.committedNodes.find(cur);
        if (mirIt == surface.committedNodes.end()) {
          break;
        }
        cur = mirIt->second.parent;
        guard++;
      }
    }
    bool anyChanged = false;
    for (Tag t : toClear) {
      uint32_t bits = 0;
      auto stIt = surface.stateBits.find(t);
      if (stIt != surface.stateBits.end()) {
        bits = stIt->second;
      }
      const uint32_t nextBits = bits & ~NUC_RN_STATE_HOVER;
      if (nextBits != bits) {
        if (setNodeStateLocked(surfaceId, t, nextBits)) {
          anyChanged = true;
        }
      } else {
        surface.hoveredTags.erase(t);
      }
    }
    return anyChanged;
  }
  std::vector<Tag> path;
  Tag cur = leafTag;
  int guard = 0;
  while (cur > 0 && guard < 256) {
    path.push_back(cur);
    auto mirIt = surface.committedNodes.find(cur);
    if (mirIt == surface.committedNodes.end()) {
      break;
    }
    cur = mirIt->second.parent;
    guard++;
  }
  return setHoverTagsLocked(surfaceId, path);
}

bool NucRnRegistry::setHoverTagsLocked(SurfaceId surfaceId, const std::vector<Tag>& hoverTags) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  std::unordered_set<Tag> nextSet;
  nextSet.reserve(hoverTags.size());
  for (Tag t : hoverTags) {
    if (t > 0) {
      nextSet.insert(t);
    }
  }

  bool anyChanged = false;

  std::vector<Tag> toClear;
  for (Tag oldTag : surface.hoveredTags) {
    if (nextSet.find(oldTag) == nextSet.end()) {
      toClear.push_back(oldTag);
    }
  }
  for (Tag t : toClear) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(t);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits = bits & ~NUC_RN_STATE_HOVER;
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, t, nextBits)) {
        anyChanged = true;
      }
    } else {
      surface.hoveredTags.erase(t);
    }
  }

  for (Tag t : nextSet) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(t);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits = bits | NUC_RN_STATE_HOVER;
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, t, nextBits)) {
        anyChanged = true;
      }
    }
  }
  return anyChanged;
}

bool NucRnRegistry::clearHoverSurfaceLocked(SurfaceId surfaceId) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  if (surface.hoveredTags.empty()) {
    return false;
  }
  std::vector<Tag> toClear(surface.hoveredTags.begin(), surface.hoveredTags.end());
  bool anyChanged = false;
  for (Tag t : toClear) {
    uint32_t bits = 0;
    auto stIt = surface.stateBits.find(t);
    if (stIt != surface.stateBits.end()) {
      bits = stIt->second;
    }
    const uint32_t nextBits = bits & ~NUC_RN_STATE_HOVER;
    if (nextBits != bits) {
      if (setNodeStateLocked(surfaceId, t, nextBits)) {
        anyChanged = true;
      }
    }
  }
  surface.hoveredTags.clear();
  return anyChanged;
}

bool NucRnRegistry::toggleCheckedIfSwitchWithHandlerLocked(SurfaceId surfaceId, Tag tag) {
  auto surfIt = surfaces_.find(surfaceId);
  if (surfIt == surfaces_.end()) {
    return false;
  }
  auto& surface = surfIt->second;
  auto nodeIt = surface.committedNodes.find(tag);
  if (nodeIt == surface.committedNodes.end()) {
    return false;
  }
  const uint32_t flags = nodeIt->second.meta ? nodeIt->second.meta->inlineFlags : 0u;
  if (nodeIt->second.componentKind != NUC_RN_KIND_SWITCH ||
      (flags & kInlineFlagHasChangeHandler) == 0) {
    return false;
  }
  uint32_t bits = 0;
  auto stIt = surface.stateBits.find(tag);
  if (stIt != surface.stateBits.end()) {
    bits = stIt->second;
  }
  const uint32_t nextBits = bits ^ NUC_RN_STATE_CHECKED;
  return setNodeStateLocked(surfaceId, tag, nextBits);
}

bool NucRnRegistry::reclassifyComponentLocked(const std::string& componentName, uint32_t newKind) {
  bool anyAffected = false;
  for (auto& [sid, surface] : surfaces_) {
    bool surfaceAffected = false;
    for (auto& [tag, node] : surface.committedNodes) {
      if (node.componentName == componentName) {
        node.componentKind = newKind;
        upsertNodeInEngineWithSurfaceLocked(sid, &surface, tag, node);
        surface.pendingReapplyTags.insert(tag);
        surfaceAffected = true;
      }
    }
    if (surfaceAffected) {
      surface.engineEpoch++;
      surface.needsEngineCommit = true;
      anyAffected = true;
    }
  }
  return anyAffected;
}
/* === /rn-targets-states === */

void NucRnRegistry::onSurfaceUnmounted(SurfaceId surfaceId) {
  bool hadMotionListeners = false;
  NucRnMotionSchedule nextSched{};
  nextSched.struct_size = sizeof(NucRnMotionSchedule);
  uint64_t nextSchedSeq = 0;
  bool hasSchedule = false;
  {
    std::lock_guard<std::mutex> lock(registryMutex_);
    auto sIt = surfaces_.find(surfaceId);
    if (sIt != surfaces_.end()) {
      hadMotionListeners = !sIt->second.motionEventMasks.empty();
    }
    if (engine_ != nullptr) {
      nuc_rn_remove_surface(engine_, surfaceId);
      nuc_rn_motion_get_schedule(engine_, NucRnMotion::nowMs(), &nextSched);
      nextSchedSeq = NucRnMotion::instance().nextScheduleSeq();
      hasSchedule = true;
    }
#ifdef __ANDROID__
    if (sIt != surfaces_.end()) revokeAndroidMountPairs(sIt->second.mountPairs);
#endif
    surfaces_.erase(surfaceId);
#ifdef __ANDROID__
    preallocTargets_.erase(surfaceId);
    hasPendingPrealloc_.store(!preallocTargets_.empty(), std::memory_order_release);
#endif
  }
  // Update ticker & enqueue JS cleanup strictly outside registryMutex_.
  if (hasSchedule) {
    NucRnMotion::instance().updateSchedule(nextSched, nextSchedSeq);
  }
  if (hadMotionListeners) {
    NucRnMotion::instance().enqueueCleanupEvent(surfaceId, 0);
  }
}

#ifdef __ANDROID__
void NucRnRegistry::bindPreallocTargetLocked(
    SurfaceId id, SurfaceState& surface,
    const std::weak_ptr<const MountingCoordinator>& mountingCoordinator) {
  auto& target = surface.preallocTarget;
  if (!target.mountingCoordinator.owner_before(mountingCoordinator) && !mountingCoordinator.owner_before(target.mountingCoordinator)) {
    return;
  }
  if (target.generation != 0) {
    clearPreallocTargetLocked(id, surface);
  }
  target = {mountingCoordinator, ++nextPreallocGeneration_};
}

void NucRnRegistry::clearPreallocTargetLocked(SurfaceId id, SurfaceState& surface) {
  revokeAndroidMountPairs(surface.mountPairs);
  for (auto& commit : surface.inFlightCommits) {
    if (commit) commit->stagedPreallocPatches.clear();
  }
  surface.waitingPrealloc.clear();
  surface.preallocHistory = {};
  preallocTargets_.erase(id);
  hasPendingPrealloc_.store(!preallocTargets_.empty(), std::memory_order_release);
}

std::vector<PendingPreallocPatch> NucRnRegistry::drainPreallocPatches() {
  std::vector<PendingPreallocPatch> out;
  decltype(preallocTargets_) targets;
  {
    std::lock_guard<std::mutex> lock(registryMutex_);
    targets = preallocTargets_;
  }
  // Fabric locks and the last strong reference to a snapshot stay outside
  // registryMutex_. Only surfaces with outstanding work need a snapshot.
  const auto roots = snapshotPulledRoots(targets);
  std::lock_guard<std::mutex> lock(registryMutex_);
  for (const auto& [sid, target] : targets) {
    auto it = surfaces_.find(sid);
    if (it == surfaces_.end() || it->second.preallocTarget.generation != target.generation) {
      continue;
    }
    auto& surface = it->second;
    const auto base = roots.find(sid);
    if (base == roots.end() || target.mountingCoordinator.expired()) {
      clearPreallocTargetLocked(sid, surface);
      continue;
    }
    if (!takePulledPreallocPatches<needsPulledPrealloc>(surface, base->second, out)) {
      preallocTargets_.erase(sid);
    }
  }
  hasPendingPrealloc_.store(!preallocTargets_.empty(), std::memory_order_release);
  return out;
}

uint64_t NucRnRegistry::claimPrealloc(
    SurfaceId surfaceId, Tag tag, uint64_t generation, uint64_t ticket) {
  std::lock_guard<std::mutex> lock(registryMutex_);
  auto it = surfaces_.find(surfaceId);
  if (it == surfaces_.end() || it->second.preallocTarget.mountingCoordinator.expired()) return 0;
  if (ownsAndroidMountTag(it->second.mountPairs, tag)) return 0;
  return claimPreallocPatch(it->second, tag, generation, ticket);
}

void NucRnRegistry::finishPreallocPatches(const std::vector<PendingPreallocPatch>& items) {
  std::lock_guard<std::mutex> lock(registryMutex_);
  for (const auto& item : items) {
    auto it = surfaces_.find(item.surfaceId);
    if (it == surfaces_.end()) continue;
    auto& surface = it->second;
    finishPreallocPatch(surface, item);
    if (!surface.waitingPrealloc.empty()) continue;
    if constexpr (needsPulledPrealloc) {
      if (std::any_of(surface.inFlightCommits.begin(), surface.inFlightCommits.end(),
                      [](const auto& c) { return c && !c->stagedPreallocPatches.empty(); })) {
        continue;
      }
    }
    preallocTargets_.erase(item.surfaceId);
  }
  hasPendingPrealloc_.store(!preallocTargets_.empty(), std::memory_order_release);
}
#endif

void NucRnRegistry::enqueueSvgInvalidations(SurfaceId surfaceId, const std::vector<Tag>& tags) {
  if (tags.empty()) {
    return;
  }
  std::lock_guard<std::mutex> sLock(svgInvalidationMutex_);
  for (Tag t : tags) {
    pendingSvgInvalidations_.emplace_back(surfaceId, t);
  }
}

std::vector<std::pair<SurfaceId, Tag>> NucRnRegistry::drainSvgInvalidations() {
  std::lock_guard<std::mutex> sLock(svgInvalidationMutex_);
  std::vector<std::pair<SurfaceId, Tag>> out;
  out.swap(pendingSvgInvalidations_);
  return out;
}

void NucRnRegistry::recordMetricsLocked(const CommitMetricsSample& sample) {
  if (metricsRing_.size() >= kMaxMetricsSamples) {
    metricsRing_.pop_front();
  }
  metricsRing_.push_back(sample);
  /* === rn-js-api === */
  if (!sample.wasSkippedFastPath || sample.engineUs > 0.0) {
    rootDirty_ = false;
    if (engine_ != nullptr) {
      NucRnMetrics engMetrics{};
      engMetrics.struct_size = sizeof(NucRnMetrics);
      nuc_rn_get_metrics(engine_, &engMetrics);
      lastCommitLayoutChanged_ = engMetrics.last_commit_layout_changed;
    }
  }
  /* === /rn-js-api === */
}

void NucRnRegistry::attachLayoutCountersLocked(
    uint64_t commitIndex,
    const LayoutPhaseCounters& counters) {
  attachLayoutCountersToRing(metricsRing_, commitIndex, counters);
}

RuntimeMetricsSnapshot NucRnRegistry::getMetricsSnapshot() {
  std::lock_guard<std::mutex> lock(registryMutex_);
  RuntimeMetricsSnapshot snap{};
  snap.abiVersion = nuc_rn_abi_version();

  NucRnMetrics engMetrics{};
  engMetrics.struct_size = sizeof(NucRnMetrics);
  if (engine_ != nullptr) {
    nuc_rn_get_metrics(engine_, &engMetrics);
  }
  snap.ruleCount = engMetrics.rule_count;
  snap.surfaceCount = static_cast<uint32_t>(surfaces_.size());
  snap.lastCommitLayoutChanged = lastCommitLayoutChanged_;

  uint32_t totalNodes = 0;
  uint32_t totalMeta = 0;
  for (const auto& [sid, surface] : surfaces_) {
    totalNodes += static_cast<uint32_t>(surface.committedNodes.size());
    totalMeta += static_cast<uint32_t>(surface.committedNodes.size());
    for (const auto& [tag, _] : surface.latestJsMetaByTag) {
      if (surface.committedNodes.find(tag) == surface.committedNodes.end()) {
        totalMeta++;
      }
    }
  }
  snap.nodeCount = totalNodes;
  snap.metaCount = totalMeta;
  snap.lastCommits.assign(metricsRing_.begin(), metricsRing_.end());
  return snap;
}

void NucRnRegistry::resetMetrics() {
  std::lock_guard<std::mutex> lock(registryMutex_);
  metricsRing_.clear();
}

NodeInspection NucRnRegistry::inspectNode(
    Tag tag,
    std::optional<SurfaceId> requestedSurfaceId,
    const PlatformNativeIdInspector& platformInspector) {
  NodeInspection info{};
  info.tag = tag;
  SurfaceId foundSurface = -1;

  {
    std::lock_guard<std::mutex> lock(registryMutex_);
    auto inspectInSurface = [&](SurfaceId sid, const SurfaceState& surface) -> bool {
      auto it = surface.committedNodes.find(tag);
      if (it == surface.committedNodes.end()) {
        return false;
      }
      const auto& node = it->second;
      info.found = true;
      info.surfaceId = sid;
      foundSurface = sid;
      const NodeMeta& meta = node.meta ? *node.meta : *emptyNodeMeta();
      info.componentName = node.componentName;
      info.className = meta.className;
      info.attrsEncoded = meta.attrsEncoded;
      info.inlineStyleKeys = meta.inlineStyleKeys;
      info.inlineFlags = meta.inlineFlags;
      info.shadowNativeId = node.shadowNativeId;
      info.appliedVisualMask = node.applied.appliedVisualMask;
      info.forcedNonCollapsable = node.applied.forcedNonCollapsable;
      info.firstSeenCommit = node.firstSeenCommit;
      info.firstStyledCommit = node.applied.firstStyledCommit;

      NucRnStylePatch patch{};
      if (engine_ != nullptr && nuc_rn_get_resolved(engine_, sid, tag, &patch) != 0) {
        info.presentLayoutMask = patch.present_layout_mask;
        info.presentVisualMask = patch.present_visual_mask;
        info.presentTextMask = patch.present_text_mask;
        info.watchedStates = patch.watched_states;
        info.backgroundColor = patch.background_color;
        info.color = patch.color;
        info.tintColor = patch.tint_color;
      }
#ifdef NUC_RN_FULL
      if (node.componentKind == NUC_RN_KIND_CSS_VIEW) {
        // The shadow-tree part is filled by `NucRnRuntime::inspectNode`, which drops `cssView`
        // when the node is not in the newest committed tree.
        CssViewInspection cssView{};
        NucRnCssViewMeta cssMeta{};
        cssMeta.struct_size = sizeof(NucRnCssViewMeta);
        if (engine_ != nullptr && nuc_rn_get_css_view_meta(engine_, sid, tag, &cssMeta) > 0) {
          constexpr uint32_t kYogaBlock =
              NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH | NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK;
          cssView.yogaBlock = (cssMeta.flags & kYogaBlock) == kYogaBlock;
        }
        info.cssView = cssView;
      }
#endif
      return true;
    };

    if (requestedSurfaceId.has_value()) {
      auto sIt = surfaces_.find(*requestedSurfaceId);
      if (sIt != surfaces_.end()) {
        inspectInSurface(sIt->first, sIt->second);
      }
    } else {
      for (const auto& [sid, surface] : surfaces_) {
        if (inspectInSurface(sid, surface)) {
          break;
        }
      }
    }
  }

  // Platform inspection runs OUTSIDE registryMutex_ (avoids main-thread deadlock).
  if (info.found && platformInspector) {
    info.platformNativeId = platformInspector(foundSurface, tag);
  }
  return info;
}

/* === rn-js-api === */
bool NucRnRegistry::setRootClasses(const std::string& classes) {
  std::lock_guard<std::mutex> lock(registryMutex_);
  if (rootClasses_ == classes) {
    return false;
  }
  rootClasses_ = classes;
  ensureEngineLocked();
  nuc_rn_set_root_classes(engine_, rootClasses_.data(), rootClasses_.size());
  rootDirty_ = true;
  for (auto& [sid, surface] : surfaces_) {
    surface.engineEpoch++;
    surface.needsEngineCommit = true;
  }
  return true;
}

NucRnRegistry::RootVarSetResult NucRnRegistry::setRootVar(
    const std::string& name,
    const std::optional<std::string>& value) {
  if (name.size() < 2 || name[0] != '-' || name[1] != '-') {
    return RootVarSetResult{false, false};
  }
  std::lock_guard<std::mutex> lock(registryMutex_);
  ensureEngineLocked();

  if (value.has_value()) {
    auto it = rootVars_.find(name);
    if (it != rootVars_.end() && it->second == *value) {
      return RootVarSetResult{true, false};
    }
    const int32_t rc =
        nuc_rn_set_root_var(engine_, name.data(), name.size(), value->data(), value->size());
    if (rc <= 0) {
      return RootVarSetResult{false, false};
    }
    rootVars_[name] = *value;
  } else {
    auto it = rootVars_.find(name);
    if (it == rootVars_.end()) {
      return RootVarSetResult{true, false};
    }
    rootVars_.erase(it);
    nuc_rn_set_root_var(engine_, name.data(), name.size(), nullptr, 0);
  }

  rootDirty_ = true;
  for (auto& [sid, surface] : surfaces_) {
    surface.engineEpoch++;
    surface.needsEngineCommit = true;
  }
  return RootVarSetResult{true, true};
}

std::pair<bool, bool> NucRnRegistry::setColorRoles(
    bool dark,
    const uint32_t* argbRoles,
    size_t count) {
  if (argbRoles == nullptr || count != NUC_RN_COLOR_ROLE_COUNT) {
    return {false, false};
  }
  std::lock_guard<std::mutex> lock(registryMutex_);
  auto& slot = dark ? colorRolesDark_ : colorRolesLight_;
  bool& hasSlot = dark ? hasColorRolesDark_ : hasColorRolesLight_;

  bool unchanged = hasSlot;
  if (unchanged) {
    for (size_t i = 0; i < NUC_RN_COLOR_ROLE_COUNT; ++i) {
      if (slot[i] != argbRoles[i]) {
        unchanged = false;
        break;
      }
    }
  }
  if (unchanged) {
    return {true, false};
  }

  for (size_t i = 0; i < NUC_RN_COLOR_ROLE_COUNT; ++i) {
    slot[i] = argbRoles[i];
  }
  hasSlot = true;

  ensureEngineLocked();
  nuc_rn_set_color_roles(engine_, dark ? 1u : 0u, slot.data(), slot.size());

  const bool affectsActiveScheme = (dark == (env_.dark != 0));
  if (affectsActiveScheme) {
    rootDirty_ = true;
    for (auto& [sid, surface] : surfaces_) {
      surface.engineEpoch++;
      surface.needsEngineCommit = true;
    }
  }
  return {true, affectsActiveScheme};
}

bool NucRnRegistry::setAccessibility(
    std::optional<bool> reducedMotion,
    std::optional<bool> highContrast) {
  std::lock_guard<std::mutex> lock(registryMutex_);
  const uint8_t nextReduced =
      reducedMotion.has_value() ? (*reducedMotion ? 1u : 0u) : env_.reduced_motion;
  const uint8_t nextContrast =
      highContrast.has_value() ? (*highContrast ? 1u : 0u) : env_.high_contrast;
  if (envInitialized_ && env_.reduced_motion == nextReduced &&
      env_.high_contrast == nextContrast) {
    return false;
  }
  env_.reduced_motion = nextReduced;
  env_.high_contrast = nextContrast;
  envInitialized_ = true;
  rootDirty_ = true;
  applyEnvironmentLocked();
  for (auto& [sid, surface] : surfaces_) {
    surface.engineEpoch++;
    surface.needsEngineCommit = true;
  }
  return true;
}

ComputedVarResult NucRnRegistry::queryVar(
    std::optional<SurfaceId> surfaceId,
    Tag tag,
    const std::string& name) {
  static constexpr int32_t kRootOnlySurfaceId = -2;
  std::lock_guard<std::mutex> lock(registryMutex_);
  ensureEngineLocked();

  if (tag <= 0) {
    if (rootDirty_) {
      // SurfaceId -2 resolves :root synchronously without clearing real surfaces' dirty flags.
      nuc_rn_commit(engine_, kRootOnlySurfaceId, nullptr, nullptr);
      rootDirty_ = false;
    }
    return NucRnValues::readVarLocked(engine_, -1, 0, name);
  }

  SurfaceId resolvedSid = -1;
  if (surfaceId.has_value()) {
    resolvedSid = *surfaceId;
  } else {
    for (const auto& [sid, surface] : surfaces_) {
      if (surface.committedNodes.find(tag) != surface.committedNodes.end()) {
        resolvedSid = sid;
        break;
      }
    }
    if (resolvedSid < 0) {
      return std::monostate{};
    }
  }

  return NucRnValues::readVarLocked(engine_, resolvedSid, tag, name);
}
/* === /rn-js-api === */

} // namespace nucss::rnlite
