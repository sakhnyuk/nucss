#pragma once

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <map>
#include <memory>
#include <mutex>
#include <new>
#include <optional>
#include <string>
#include <string_view>
#include <type_traits>
#include <unordered_map>
#include <utility>
#include <vector>

#include "nucss_rn.h"

namespace nucss::rnlite::mount {

using Weak = std::weak_ptr<const void>;

// Only audited ConcreteComponentDescriptor specializations may make a
// carrier. A target registration or a matching JS name is insufficient.
enum class Host { Other, View, Scroll, Image, Paragraph, Native, Svg, SafeArea };
enum class Manager { Default, Vertical, Horizontal };

// Android Clang RTTI. Match all three concrete types, including the complete
// template arguments of generated nodes. Do not import private DSO symbols.
// This is an exclusion check, never a basis for a downcast.
struct HostTypes {
  std::string_view name, node, descriptor, props;
  Host host;
};

inline constexpr HostTypes hostTypes[] = {
    {"ScrollView", "20ScrollViewShadowNode", "27ConcreteComponentDescriptorINS0_20ScrollViewShadowNodeEE",
     "27HostPlatformScrollViewProps", Host::Scroll},
    {"AndroidHorizontalScrollContentView", "44AndroidHorizontalScrollContentViewShadowNode",
     "27ConcreteComponentDescriptorINS0_44AndroidHorizontalScrollContentViewShadowNodeEE",
     "21HostPlatformViewProps", Host::Native},
    {"Image", "15ImageShadowNode", "24ImageComponentDescriptor", "10ImageProps", Host::Image},
    {"Paragraph", "19ParagraphShadowNode", "28ParagraphComponentDescriptor",
     "26HostPlatformParagraphProps", Host::Paragraph},
    {"SelectableParagraph", "29SelectableParagraphShadowNode", "38SelectableParagraphComponentDescriptor",
     "26HostPlatformParagraphProps", Host::Paragraph},
    {"AndroidTextInput", "26AndroidTextInputShadowNode", "35AndroidTextInputComponentDescriptor",
     "21AndroidTextInputProps", Host::Native},
    {"AndroidProgressBar", "28AndroidProgressBarShadowNode", "37AndroidProgressBarComponentDescriptor",
     "23AndroidProgressBarProps", Host::Native},
    {"AndroidSwitch", "23AndroidSwitchShadowNode", "32AndroidSwitchComponentDescriptor",
     "18AndroidSwitchProps", Host::Native},
    {"ModalHostView", "23ModalHostViewShadowNode", "32ModalHostViewComponentDescriptor",
     "18ModalHostViewProps", Host::Native},
    {"SafeAreaView", "22SafeAreaViewShadowNode", "31SafeAreaViewComponentDescriptor",
     "17SafeAreaViewProps", Host::Native},
    {"VirtualView", "21VirtualViewShadowNode", "27ConcreteComponentDescriptorINS0_21VirtualViewShadowNodeEE",
     "16VirtualViewProps", Host::Native},
    {"RNCSafeAreaView", "25RNCSafeAreaViewShadowNode", "34RNCSafeAreaViewComponentDescriptor",
     "20RNCSafeAreaViewProps", Host::SafeArea},
};

// The generated node type is ConcreteViewShadowNode<Name, Props, Emitter,
// StateData>. Its descriptor embeds exactly the same node specialization.
struct GeneratedTypes {
  std::string_view name, symbol, emitter, props;
  Host host;
};

inline constexpr GeneratedTypes generatedTypes[] = {
    {"RNSVGSvgViewAndroid", "32RNSVGSvgViewAndroidComponentName", "31RNSVGSvgViewAndroidEventEmitter",
     "24RNSVGSvgViewAndroidProps", Host::Svg},
    {"AndroidDrawerLayout", "32AndroidDrawerLayoutComponentName", "31AndroidDrawerLayoutEventEmitter",
     "24AndroidDrawerLayoutProps", Host::Native},
    {"AndroidSwipeRefreshLayout", "38AndroidSwipeRefreshLayoutComponentName",
     "37AndroidSwipeRefreshLayoutEventEmitter", "30AndroidSwipeRefreshLayoutProps", Host::Native},
    {"ActivityIndicatorView", "34ActivityIndicatorViewComponentName", "33ActivityIndicatorViewEventEmitter",
     "26ActivityIndicatorViewProps", Host::Native},
    {"DebuggingOverlay", "29DebuggingOverlayComponentName", "28DebuggingOverlayEventEmitter",
     "21DebuggingOverlayProps", Host::Native},
};

inline Host concreteHost(std::string_view name, std::string_view node,
                         std::string_view descriptor, std::string_view props) {
  auto strip = [](std::string_view& type) {
    constexpr std::string_view prefix = "N8facebook5react";
    if (!type.starts_with(prefix) || !type.ends_with("E")) return false;
    type.remove_prefix(prefix.size());
    type.remove_suffix(1);
    return true;
  };
  if (!strip(node) || !strip(descriptor) || !strip(props)) return Host::Other;
  for (const auto& t : hostTypes) {
    if (name == t.name && node == t.node && descriptor == t.descriptor && props == t.props) return t.host;
  }
  auto take = [](std::string_view& text, std::string_view prefix) {
    if (!text.starts_with(prefix)) return false;
    text.remove_prefix(prefix.size());
    return true;
  };
  for (const auto& t : generatedTypes) {
    if (name != t.name || props != t.props) continue;
    if (take(descriptor, "27ConcreteComponentDescriptorINS0_") &&
        take(descriptor, node) && descriptor == "EE" &&
        take(node, "22ConcreteViewShadowNodeIXadsoKcL_ZNS0_") &&
        take(node, t.symbol) && take(node, "EEEENS0_") && take(node, props) &&
        take(node, "ENS0_") && take(node, t.emitter) && node == "ENS0_9StateDataEE") return t.host;
  }
  return Host::Other;
}

// CSS glyph attributes travel on the original ParagraphState. Keep React
// writes in the ancestry, and exclude only the CSS clone's glyph projection
// when checking its raw map against the manager setters.
inline bool stateTextKey(Host host, std::string_view key) {
  if (host != Host::Paragraph) return false;
  return key == "color" || key == "fontFamily" || key == "fontSize" || key == "fontWeight" ||
      key == "fontStyle" || key == "lineHeight" || key == "letterSpacing" || key == "fontVariant" ||
      key == "textTransform" || key == "textDecorationLine" || key == "textDecorationColor" ||
      key == "textDecorationStyle" || key == "textShadowColor" || key == "textShadowOffset" ||
      key == "textShadowRadius";
}

// Chosen once at birth, before staging either the initial payload or a
// replacement. Older JS bindings never negotiate the new route.
struct Route {
  bool pair{false};
  bool canStartPrealloc{false};
};

inline Route route(bool enabled, bool host, bool formsView, bool occupied, bool waiting) {
  const bool pair = (enabled && host) || occupied;
  return {pair, !pair && formsView && !waiting};
}

// Reject aliases even when two shared_ptrs use the same control block.
struct Identity {
  Weak owner;
  const void* address{};

  template <class T>
  explicit Identity(const std::shared_ptr<T>& p) : owner(p), address(p.get()) {}

  template <class T>
  bool matches(const std::shared_ptr<T>& p) const {
    return address && address == p.get() && !owner.expired() &&
        !owner.owner_before(p) && !p.owner_before(owner);
  }
};

// On Android, setting EditText's background can reset its padding to
// the theme insets. Only the winning transaction has the final Yoga
// measurements. Match exact CSS props there, including coalesced pulls.
class InputPaddingUpdates {
 public:
  template <class Node, class Ptr>
  void watch(const Node& node, const Ptr& props) {
    std::lock_guard guard(mutex_);
    if (revoked_) return;
    entries_.try_emplace(props, Entry{node.getTag(), props.get(), Identity(node.getEventEmitter())});
    active_.store(true, std::memory_order_release);
  }

  bool active() const { return active_.load(std::memory_order_acquire); }

  template <class List>
  void pull(int surface, List& mutations) {
    if (!active()) return;
    using M = typename List::value_type;
    std::lock_guard guard(mutex_);
    for (auto& mutation : mutations) {
      if (mutation.type != M::Update && mutation.type != M::Insert) continue;
      const auto& next = mutation.newChildShadowView;
      if (!next.props || next.surfaceId != surface) continue;
      const auto it = entries_.find(next.props);
      if (it == entries_.end() || it->second.tag != next.tag ||
          it->second.address != next.props.get() || !it->second.emitter.matches(next.eventEmitter)) continue;
      entries_.erase(it);
      auto& old = mutation.oldChildShadowView;
      if (mutation.type != M::Update || mutation.mutatedViewIsVirtual() ||
          old.props == next.props || old.tag != next.tag || old.eventEmitter != next.eventEmitter ||
          old.layoutMetrics.contentInsets != next.layoutMetrics.contentInsets) continue;
      // Fabric emits UpdatePadding after UpdateProps only on an inset
      // difference. Invalidate the comparison copy, never the tree or
      // the new measurements. This also covers an explicit zero inset.
      auto& left = old.layoutMetrics.contentInsets.left;
      left = left == 0 ? 1 : 0;
    }
    std::erase_if(entries_, [](const auto& item) {
      return item.first.expired() || item.second.emitter.owner.expired();
    });
    active_.store(!entries_.empty(), std::memory_order_release);
  }

  void revoke() {
    std::lock_guard guard(mutex_);
    revoked_ = true;
    entries_.clear();
    active_.store(false, std::memory_order_release);
  }

 private:
  struct Entry {
    int tag;
    const void* address;
    Identity emitter;
  };
  std::map<Weak, Entry, std::owner_less<>> entries_;
  std::mutex mutex_;
  std::atomic<bool> active_{false};
  bool revoked_{false};
};

template <class Ptr>
bool separate(const Ptr& a, const Ptr& b) {
  return a && b && a.get() != b.get() && (a.owner_before(b) || b.owner_before(a));
}

template <class Map, class Keys>
std::optional<Map> follow(Map react, const Map& normalized, const Keys& keys) {
  // RN can merge rawProps from an unmounted predecessor, including CSS.
  // Only keys in the actual React write belong to this branch.
  for (const auto& key : keys) {
    auto it = normalized.find(key);
    if (it == normalized.end()) return std::nullopt;
    react.insert_or_assign(key, it->second);
  }
  return react;
}

template <class Map, class Value>
Map difference(const Map& origin, const Map& target, const Value& reset) {
  Map writes;
  for (const auto& [key, value] : target) {
    auto it = origin.find(key);
    if (it == origin.end() ? value != reset : it->second != value) writes.emplace(key, value);
  }
  for (const auto& [key, value] : origin) {
    if (!target.count(key) && value != reset) writes.emplace(key, reset);
  }
  return writes;
}

// A reset for an already mounted View can materialize the default opacity
// or expand a React shorthand into a side/corner. Before the first Insert
// R already supplies these values. Validate the expansion, but never turn
// it into a new explicit React key or a redundant Update.
template <class Map, class Value>
bool matchesVisualReset(uint64_t mask, const std::string& key, const Value& value,
                        const Map& react, const Map& target) {
  if (key == "opacity") {
    return (mask & (NUC_RN_VISUAL_VISIBILITY | NUC_RN_VISUAL_OPACITY)) && value == 1.0;
  }
  const auto matches = [&](uint64_t bit, const char* side, const char* shorthand) {
    if (!(mask & bit) || key != side) return false;
    auto original = react.find(shorthand);
    auto current = target.find(shorthand);
    return original != react.end() && original->second == value &&
        current != target.end() && current->second == value;
  };
  return matches(NUC_RN_VISUAL_BORDER_TOP_COLOR, "borderTopColor", "borderColor") ||
      matches(NUC_RN_VISUAL_BORDER_RIGHT_COLOR, "borderRightColor", "borderColor") ||
      matches(NUC_RN_VISUAL_BORDER_BOTTOM_COLOR, "borderBottomColor", "borderColor") ||
      matches(NUC_RN_VISUAL_BORDER_LEFT_COLOR, "borderLeftColor", "borderColor") ||
      matches(NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS, "borderTopLeftRadius", "borderRadius") ||
      matches(NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS, "borderTopRightRadius", "borderRadius") ||
      matches(NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS, "borderBottomRightRadius", "borderRadius") ||
      matches(NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS, "borderBottomLeftRadius", "borderRadius");
}

template <class Ptr>
struct Delivery {
  Ptr initial;
  Ptr patch;
};

// One family, one emitter. Only private copies survive between callbacks.
// Never store the final props strongly in their own weak index.
template <class Ptr, class Map>
struct Life {
  using Values = std::shared_ptr<const Map>;
  struct Frame {
    const void* address;
    Values react;
    std::optional<Map> writes;
    Ptr patch;
  };

  Identity family;
  Identity emitter;
  uintptr_t handle;
  const char* name;
  Manager manager;
  Ptr initial;
  Values origin;
  std::map<Weak, Frame, std::owner_less<>> frames;
  size_t prepared{0};
  bool hadStyle{false};
  Weak cursor;

  template <class Node>
  Life(const Node& node, Ptr copy, Map values, Manager platform)
      : family(node.getFamilyShared()), emitter(node.getEventEmitter()),
        handle(static_cast<uintptr_t>(node.getComponentHandle())), name(node.getComponentName()),
        manager(platform),
        initial(std::move(copy)), origin(std::make_shared<const Map>(std::move(values))) {
    remember(node.getProps(), origin);
  }

  template <class Node>
  bool matches(const Node& node) const {
    return handle == static_cast<uintptr_t>(node.getComponentHandle()) && name == node.getComponentName() &&
        family.matches(node.getFamilyShared()) && emitter.matches(node.getEventEmitter());
  }

  bool expired() const { return family.owner.expired() || emitter.owner.expired(); }

  Frame* find(const Ptr& props) {
    auto it = frames.find(props);
    return it != frames.end() && it->second.address == props.get() ? &it->second : nullptr;
  }

  bool remember(const Ptr& props, const Values& react) {
    auto [it, added] = frames.try_emplace(props, Frame{props.get(), react, {}, {}});
    return added || (it->second.address == props.get() && *it->second.react == *react);
  }

  bool prepare(const Ptr& props, const Values& react, Map writes, Ptr&& patch) {
    if (bool(patch) != !writes.empty() || !remember(props, react)) return false;
    auto& frame = *find(props);
    if (frame.writes) return *frame.writes == writes;
    frame.writes.emplace(std::move(writes));
    frame.patch = std::move(patch);
    ++prepared;
    return true;
  }

  template <class View>
  std::optional<Delivery<Ptr>> select(const View& view) {
    if (!prepared || expired() || handle != static_cast<uintptr_t>(view.componentHandle) ||
        name != view.componentName ||
        !emitter.matches(view.eventEmitter)) return {};
    auto* frame = find(view.props);
    if (!frame || !frame->writes) return {};
    return Delivery<Ptr>{initial, frame->patch};
  }

  // Charge a bounded amount to each new branch. The caller also services
  // idle families on subsequent commits, outside Fabric's MountingCoordinator lock.
  void sweep(std::vector<Ptr>& garbage) {
    auto it = frames.upper_bound(cursor);
    if (it == frames.end()) it = frames.begin();
    for (int i = 0; i < 4 && it != frames.end(); ++i) {
      if (it->first.expired()) {
        if (it->second.patch) garbage.push_back(std::move(it->second.patch));
        if (it->second.writes) --prepared;
        it = frames.erase(it);
      } else {
        cursor = it++->first;
      }
    }
    if (it == frames.end()) cursor.reset();
  }
};

// Only a complete, unique, non-virtual Create + Insert can be rewritten.
// Keep the original Insert (including its exact props pointer) for RN's
// StubViewTree and subsequent updates. No user callbacks or RN locks here.
template <class List, class Lookup, class Close>
void rewrite(List& input, int surface, Lookup lookup, Close close) {
  using M = typename List::value_type;
  using Ptr = decltype(std::declval<M>().newChildShadowView.props);
  constexpr auto none = static_cast<size_t>(-1);
  struct Pair {
    size_t create{static_cast<size_t>(-1)};
    size_t insert{static_cast<size_t>(-1)};
    bool invalid{false};
    std::optional<Delivery<Ptr>> plan;
    std::optional<M> update;
  };
  std::unordered_map<int, Pair> pairs;
  for (size_t i = 0; i < input.size(); ++i) {
    const auto& m = input[i];
    const auto& v = m.newChildShadowView;
    const auto old = m.oldChildShadowView.tag;
    if (old > 0) pairs[old].invalid = true;
    if (v.tag <= 0) continue;
    auto& p = pairs[v.tag];
    if (old || v.surfaceId != surface || !v.props || m.mutatedViewIsVirtual()) p.invalid = true;
    if (m.type == M::Create) {
      if (p.create != none || m.parentTag != -1 || m.index != -1) p.invalid = true;
      p.create = i;
    } else if (m.type == M::Insert) {
      if (p.insert != none || p.create == none || m.parentTag <= 0 || m.index < 0) p.invalid = true;
      p.insert = i;
    } else {
      p.invalid = true;
    }
  }
  size_t extra = 0;
  for (auto& entry : pairs) {
    auto& p = entry.second;
    if (p.invalid || p.create == none || p.insert == none || p.create >= p.insert) continue;
    const auto& a = input[p.create].newChildShadowView;
    const auto& b = input[p.insert].newChildShadowView;
    if (a.componentHandle != b.componentHandle || a.componentName != b.componentName ||
        a.traits.get() != b.traits.get() || !Identity(a.props).matches(b.props) ||
        !Identity(a.eventEmitter).matches(b.eventEmitter) || a.state != b.state ||
        a.layoutMetrics != b.layoutMetrics) continue;
    p.plan = lookup(b);
    if (p.plan && p.plan->patch) {
      auto from = b;
      auto to = b;
      from.props = p.plan->initial;
      to.props = p.plan->patch;
      p.update.emplace(M::UpdateMutation(std::move(from), std::move(to), 0));
      ++extra;
    }
  }
  // Complete all allocations and mutation construction before modifying input.
  static_assert(std::is_nothrow_move_constructible_v<M>);
  List result;
  result.reserve(input.size() + extra);
  for (size_t i = 0; i < input.size(); ++i) {
    auto& m = input[i];
    if (m.type == M::Create || m.type == M::Insert) {
      auto it = pairs.find(m.newChildShadowView.tag);
      if (it != pairs.end() && it->second.plan) {
        auto& p = it->second;
        if (i == p.create) m.newChildShadowView.props = p.plan->initial;
        if (i == p.insert && p.update) result.push_back(std::move(*p.update));
      }
    }
    result.push_back(std::move(m));
  }
  input.swap(result);
  // Update means this family already mounted. A partial or transformed
  // transaction must also never be followed by a guessed JNI compensation.
  for (const auto& entry : pairs) close(entry.first);
}


// One index per surface generation. The MountingCoordinator callback takes only this
// mutex. All JSI work and typed copies occur between the two lookup phases.
template <class Ptr, class Map>
class Index {
  // Read the RN node before taking mutex_. Only identity comparisons and
  // local data structures are needed while the index is locked.
  struct Key {
    int tag, surface;
    uintptr_t handle;
    const char* name;
    std::shared_ptr<const void> family, emitter;
    Ptr props;

    template <class Node>
    explicit Key(const Node& n)
        : tag(n.getTag()), surface(n.getSurfaceId()),
          handle(static_cast<uintptr_t>(n.getComponentHandle())), name(n.getComponentName()),
          family(n.getFamilyShared()), emitter(n.getEventEmitter()), props(n.getProps()) {}
    int getTag() const { return tag; }
    int getSurfaceId() const { return surface; }
    uintptr_t getComponentHandle() const { return handle; }
    const char* getComponentName() const { return name; }
    const auto& getFamilyShared() const { return family; }
    const auto& getEventEmitter() const { return emitter; }
    const auto& getProps() const { return props; }
  };

 public:
  using Entry = Life<Ptr, Map>;
  using Values = typename Entry::Values;
  explicit Index(int surface) : surface_(surface) {}

  template <class Node>
  void create(const Node& source, Ptr initial, Map origin, Manager manager = Manager::Default) {
    const Key node(source);
    if (node.getSurfaceId() != surface_ || !separate(node.getProps(), initial)) return;
    auto entry = std::make_unique<Entry>(node, std::move(initial), std::move(origin), manager);
    collect();
    std::lock_guard guard(mutex_);
    if (revoked_) return;
    const auto tag = node.getTag();
    auto it = lives_.find(tag);
    if (it != lives_.end()) {
      close(tag);
      if (!it->second.emitter.expired()) return;
      lives_.erase(it);
    }
    lives_.emplace(tag, Slot{node.getEventEmitter(), std::move(entry)});
  }

  bool owns(int tag) const {
    std::lock_guard guard(mutex_);
    auto it = lives_.find(tag);
    return it != lives_.end() && !it->second.emitter.expired();
  }

  template <class Node>
  Route routeFor(const Node& source, bool formsView, bool waiting) const {
    const Key node(source);
    std::lock_guard guard(mutex_);
    if (node.surface != surface_) return {};
    auto it = lives_.find(node.tag);
    const bool occupied = it != lives_.end() && !it->second.emitter.expired();
    const bool captured = occupied && !revoked_ && it->second.entry &&
        it->second.entry->matches(node);
    // A retired emitter can still be in a queued transaction. Reject a
    // conflicting owner without giving it access to either delivery path.
    if (occupied && !captured) return {};
    return route(true, captured, formsView, false, waiting);
  }

  template <class Node>
  bool tracks(const Node& source) const {
    const Key node(source);
    std::lock_guard guard(mutex_);
    return find(node) != nullptr;
  }

  template <class Node>
  bool hasStyle(const Node& source) const {
    const Key node(source);
    std::lock_guard guard(mutex_);
    auto* life = find(node);
    return life && life->hadStyle;
  }

  template <class Node, class Read>
  void clone(const Node& source, const Node& prior, Read read) {
    const Key node(source), previous(prior);
    if (node.getTag() != previous.getTag() || previous.getSurfaceId() != surface_) return;
    Values react, origin;
    std::vector<Ptr> discarded;
    {
      std::lock_guard guard(mutex_);
      auto* life = find(node);
      if (!life || !life->matches(previous)) return;
      auto* parent = life->find(previous.getProps());
      if (!parent) return;
      react = parent->react;
      origin = life->origin;
    }
    auto next = read(*react);
    if (!next) return;
    auto values = std::make_shared<const Map>(std::move(*next));
    std::lock_guard guard(mutex_);
    auto* life = find(node);
    if (!life || life->origin != origin) return;
    sweep(*life, discarded);
    if (!life->remember(node.getProps(), values)) close(node.getTag());
  }

  template <class Node>
  Values reactFor(const Node& source) const {
    const Key node(source);
    std::lock_guard guard(mutex_);
    auto* life = find(node);
    auto* frame = life ? life->find(node.props) : nullptr;
    return frame ? frame->react : nullptr;
  }

  template <class Node, class Value, class Copy>
  void prepare(const Node& from, const Node& to, const Map& css, const Map& raw,
               const Value& reset, Copy copy, uint64_t resetVisual = 0,
               Manager manager = Manager::Default, const Value* svgDefault = nullptr) {
    const Key input(from), output(to);
    if (input.getTag() != output.getTag() || input.getSurfaceId() != surface_) return;
    Values react, origin;
    std::vector<Ptr> discarded;
    {
      std::lock_guard guard(mutex_);
      auto* life = find(output);
      if (!life || !life->matches(input) || life->manager != manager) return;
      auto* frame = life->find(input.getProps());
      if (!frame) return;
      // Layout-only CSS can create a new props owner before the first visual
      // style. Retain its React ancestry without activating the delegate.
      if (css.empty() && !life->hadStyle) {
        sweep(*life, discarded);
        if (!life->remember(output.getProps(), frame->react)) close(output.getTag());
        return;
      }
      react = frame->react;
      origin = life->origin;
    }
    auto target = *react;
    for (const auto& [key, value] : css) target.insert_or_assign(key, value);
    // An untouched SvgView already starts black. If React originally supplied
    // color, removing it requires an explicit black, because null means zero.
    const bool svgRestore = svgDefault && !css.contains("color") &&
        (!react->contains("color") || react->at("color") == reset);
    if (svgRestore) {
      if (!raw.contains("color") || raw.at("color") != *svgDefault) return;
      if (origin->contains("color")) target.insert_or_assign("color", *svgDefault);
      else target.erase("color");
    }
    for (const auto& [key, value] : raw) {
      if (svgRestore && key == "color" && value == *svgDefault) continue;
      const auto it = target.find(key);
      const auto& expected = it == target.end() ? reset : it->second;
      if (value == expected) continue;
      if (!resetVisual || expected != reset || css.contains(key) ||
          !matchesVisualReset(resetVisual, key, value, *react, target)) return;
    }
    auto writes = difference(*origin, target, reset);
    Ptr patch;
    if (!writes.empty()) {
      patch = copy(writes);
      if (!separate(output.getProps(), patch) || !separate(input.getProps(), patch)) return;
    }
    std::lock_guard guard(mutex_);
    auto* life = find(output);
    if (!life || life->origin != origin) return;
    if (patch && !separate(life->initial, patch)) return;
    sweep(*life, discarded);
    life->hadStyle = true;
    const bool first = !life->prepared;
    if (!life->prepare(output.getProps(), react, std::move(writes), std::move(patch))) {
      close(output.getTag());
    } else if (first) {
      armed_.fetch_add(1, std::memory_order_release);
    }
  }

  bool active() const { return armed_.load(std::memory_order_acquire) != 0; }

  template <class List>
  void pull(int surface, List& mutations) {
    if (surface != surface_ || mutations.empty() || !active()) return;
    std::lock_guard guard(mutex_);
    if (revoked_ || !active()) return;
    // Keep all private objects alive past this MountingCoordinator callback.
    try {
      retired_.reserve(retired_.size() + std::min(lives_.size(), mutations.size() * 2));
      rewrite(mutations, surface, [&](const auto& view) -> std::optional<Delivery<Ptr>> {
        auto it = lives_.find(view.tag);
        if (it == lives_.end() || !it->second.entry) return {};
        return it->second.entry->select(view);
      }, [&](int tag) { close(tag); });
    } catch (const std::bad_alloc&) {
      // All allocations precede the first move. Keep RN's original list
      // intact and disable this generation, never switch it to JNI.
      revoked_ = true;
      armed_.store(0, std::memory_order_release);
    }
  }

  void collect() {
    decltype(retired_) garbage;
    std::vector<Ptr> discarded;
    std::lock_guard guard(mutex_);
    garbage.swap(retired_);
    auto it = lives_.upper_bound(cursor_);
    if (it == lives_.end()) it = lives_.begin();
    for (int i = 0; i < 4 && it != lives_.end(); ++i) {
      auto current = it++;
      cursor_ = current->first;
      auto& slot = current->second;
      if (slot.entry && slot.entry->expired()) close(cursor_);
      if (slot.entry) sweep(*slot.entry, discarded);
      else if (slot.emitter.expired()) lives_.erase(current);
    }
    if (it == lives_.end()) cursor_ = 0;
  }

  void revoke() {
    decltype(lives_) lives;
    decltype(retired_) garbage;
    std::lock_guard guard(mutex_);
    revoked_ = true;
    armed_.store(0, std::memory_order_release);
    lives.swap(lives_);
    garbage.swap(retired_);
  }

 private:
  // An extracted transaction may still own the emitter after its family
  // expires. Block a second route until that last UI owner goes away.
  struct Slot {
    Weak emitter;
    std::unique_ptr<Entry> entry;
  };

  template <class Node>
  Entry* find(const Node& node) const {
    if (revoked_ || node.getSurfaceId() != surface_) return nullptr;
    auto it = lives_.find(node.getTag());
    if (it == lives_.end() || !it->second.entry) return nullptr;
    return it->second.entry->matches(node) ? it->second.entry.get() : nullptr;
  }

  void close(int tag) {
    auto it = lives_.find(tag);
    if (it == lives_.end() || !it->second.entry) return;
    if (it->second.entry->prepared) armed_.fetch_sub(1, std::memory_order_release);
    retired_.push_back(std::move(it->second.entry));
  }

  void sweep(Entry& life, std::vector<Ptr>& discarded) {
    const bool armed = life.prepared != 0;
    life.sweep(discarded);
    if (armed && !life.prepared) armed_.fetch_sub(1, std::memory_order_release);
  }

  const int surface_;
  mutable std::mutex mutex_;
  std::map<int, Slot> lives_;
  std::vector<std::unique_ptr<Entry>> retired_;
  std::atomic<size_t> armed_{0};
  int cursor_{0};
  bool revoked_{false};
};

} // namespace nucss::rnlite::mount
