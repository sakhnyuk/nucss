#pragma once

#include <cstdint>
#include <iterator>

#include "nucss_rn.h"

namespace nucss::rnlite {

// Keep typed Fabric props, raw props and the inline paint baseline in agreement.
// Mode is facebook::react::BlendMode in Fabric. Its ordinals are not part of our ABI.
template <typename Mode>
struct BlendModeEntry {
  uint8_t code;
  Mode mode;
  const char* name;
};

template <typename Mode>
inline constexpr BlendModeEntry<Mode> kBlendModes[] = {
    {NUC_RN_BLEND_MODE_NORMAL, Mode::Normal, "normal"},
    {NUC_RN_BLEND_MODE_MULTIPLY, Mode::Multiply, "multiply"},
    {NUC_RN_BLEND_MODE_SCREEN, Mode::Screen, "screen"},
    {NUC_RN_BLEND_MODE_OVERLAY, Mode::Overlay, "overlay"},
    {NUC_RN_BLEND_MODE_DARKEN, Mode::Darken, "darken"},
    {NUC_RN_BLEND_MODE_LIGHTEN, Mode::Lighten, "lighten"},
    {NUC_RN_BLEND_MODE_COLOR_DODGE, Mode::ColorDodge, "color-dodge"},
    {NUC_RN_BLEND_MODE_COLOR_BURN, Mode::ColorBurn, "color-burn"},
    {NUC_RN_BLEND_MODE_HARD_LIGHT, Mode::HardLight, "hard-light"},
    {NUC_RN_BLEND_MODE_SOFT_LIGHT, Mode::SoftLight, "soft-light"},
    {NUC_RN_BLEND_MODE_DIFFERENCE, Mode::Difference, "difference"},
    {NUC_RN_BLEND_MODE_EXCLUSION, Mode::Exclusion, "exclusion"},
    {NUC_RN_BLEND_MODE_HUE, Mode::Hue, "hue"},
    {NUC_RN_BLEND_MODE_SATURATION, Mode::Saturation, "saturation"},
    {NUC_RN_BLEND_MODE_COLOR, Mode::Color, "color"},
    {NUC_RN_BLEND_MODE_LUMINOSITY, Mode::Luminosity, "luminosity"},
    {NUC_RN_BLEND_MODE_PLUS_LIGHTER, Mode::PlusLighter, "plus-lighter"},
};

template <typename Mode>
constexpr BlendModeEntry<Mode> blendMode(uint8_t code) noexcept {
  return kBlendModes<Mode>[code < std::size(kBlendModes<Mode>) ? code : NUC_RN_BLEND_MODE_NORMAL];
}

template <typename Mode>
constexpr uint8_t blendModeCode(Mode mode) noexcept {
  for (const auto& entry : kBlendModes<Mode>) {
    if (entry.mode == mode) return entry.code;
  }
  return NUC_RN_BLEND_MODE_NORMAL;
}

// Android rawProps may contain only the latest React delta. When an important
// rule goes away, the typed baseline still carries the unchanged inline mode.
template <typename Mode>
constexpr const char* androidBlendModeReset(Mode baseline) noexcept {
  return blendMode<Mode>(blendModeCode(baseline)).name;
}

} // namespace nucss::rnlite
