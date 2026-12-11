#import "NucRnColorRoles.h"

#import <UIKit/UIKit.h>

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <optional>

#include "NucRnRuntime.h"
#include "nucss_rn.h"

namespace {

uint8_t clampByte(CGFloat value) {
  const double clamped = std::clamp(static_cast<double>(value), 0.0, 1.0);
  return static_cast<uint8_t>(std::lround(clamped * 255.0));
}

uint32_t packResolvedUIColor(UIColor *color, UITraitCollection *traits) {
  if (color == nil) {
    return 0u;
  }
  UIColor *resolved = [color resolvedColorWithTraitCollection:traits];
  CGFloat r = 0.0, g = 0.0, b = 0.0, a = 0.0;
  if (![resolved getRed:&r green:&g blue:&b alpha:&a]) {
    CGColorSpaceRef extSrgb = CGColorSpaceCreateWithName(kCGColorSpaceExtendedSRGB);
    if (extSrgb != nullptr) {
      CGColorRef converted = CGColorCreateCopyByMatchingToColorSpace(
          extSrgb, kCGRenderingIntentDefault, resolved.CGColor, nullptr);
      CGColorSpaceRelease(extSrgb);
      if (converted != nullptr) {
        const size_t n = CGColorGetNumberOfComponents(converted);
        const CGFloat *comps = CGColorGetComponents(converted);
        if (comps != nullptr && n >= 4) {
          r = comps[0];
          g = comps[1];
          b = comps[2];
          a = comps[3];
        } else if (comps != nullptr && n == 2) {
          r = g = b = comps[0];
          a = comps[1];
        }
        CGColorRelease(converted);
      }
    }
  }
  const uint32_t ab = clampByte(a);
  const uint32_t rb = clampByte(r);
  const uint32_t gb = clampByte(g);
  const uint32_t bb = clampByte(b);
  return (ab << 24u) | (rb << 16u) | (gb << 8u) | bb;
}

UIWindow *findKeyWindowOnMain() {
  UIWindow *activeNormalKey = nil;
  UIWindow *activeNormalVisible = nil;
  UIWindow *anyNormalKey = nil;
  UIWindow *fallback = nil;
  for (UIScene *scene in [UIApplication sharedApplication].connectedScenes) {
    if (![scene isKindOfClass:[UIWindowScene class]]) {
      continue;
    }
    UIWindowScene *windowScene = (UIWindowScene *)scene;
    const BOOL isForegroundActive =
        (windowScene.activationState == UISceneActivationStateForegroundActive);
    for (UIWindow *window in windowScene.windows) {
      if (window.isHidden) {
        continue;
      }
      const BOOL isNormalLevel = (window.windowLevel == UIWindowLevelNormal);
      if (isForegroundActive && isNormalLevel) {
        if (window.isKeyWindow && activeNormalKey == nil) {
          activeNormalKey = window;
        } else if (activeNormalVisible == nil) {
          activeNormalVisible = window;
        }
      } else if (isNormalLevel && window.isKeyWindow && anyNormalKey == nil) {
        anyNormalKey = window;
      } else if (fallback == nil) {
        fallback = window;
      }
    }
  }
  if (activeNormalKey != nil) return activeNormalKey;
  if (activeNormalVisible != nil) return activeNormalVisible;
  if (anyNormalKey != nil) return anyNormalKey;
  return fallback;
}

std::array<uint32_t, NUC_RN_COLOR_ROLE_COUNT> resolveRolesForStyle(
    UIWindow * _Nullable window,
    UITraitCollection *baseTraits,
    UIUserInterfaceStyle style) {
  UITraitCollection *styleTrait =
      [UITraitCollection traitCollectionWithUserInterfaceStyle:style];
  UITraitCollection *traits =
      [UITraitCollection traitCollectionWithTraitsFromCollections:@[ baseTraits, styleTrait ]];

  UIColor *accent = (window != nil && window.tintColor != nil) ? window.tintColor : [UIColor tintColor];
  if (accent == nil) {
    accent = [UIColor systemBlueColor];
  }

  // Exact 1:1 mapping with crates/css-schema/src/style.rs ColorRole (0..=25) & docs/JS-VALUES.md.
  NSArray<UIColor *> *palette = @[
    [UIColor labelColor],                             // 0  --label
    [UIColor secondaryLabelColor],                    // 1  --secondary-label
    [UIColor tertiaryLabelColor],                     // 2  --tertiary-label
    [UIColor quaternaryLabelColor],                   // 3  --quaternary-label
    [UIColor placeholderTextColor],                   // 4  --placeholder
    [UIColor linkColor],                              // 5  --link
    accent,                                           // 6  --accent
    [UIColor separatorColor],                         // 7  --separator
    [UIColor systemBackgroundColor],                  // 8  --background
    [UIColor secondarySystemBackgroundColor],         // 9  --secondary-background
    [UIColor tertiarySystemBackgroundColor],          // 10 --tertiary-background
    [UIColor systemGroupedBackgroundColor],           // 11 --grouped-background
    [UIColor secondarySystemGroupedBackgroundColor],  // 12 --secondary-grouped-background
    [UIColor systemFillColor],                        // 13 --fill
    [UIColor secondarySystemFillColor],               // 14 --secondary-fill
    [UIColor systemRedColor],                         // 15 --system-red
    [UIColor systemOrangeColor],                      // 16 --system-orange
    [UIColor systemYellowColor],                      // 17 --system-yellow
    [UIColor systemGreenColor],                       // 18 --system-green
    [UIColor systemTealColor],                        // 19 --system-teal
    [UIColor systemBlueColor],                        // 20 --system-blue
    [UIColor systemIndigoColor],                      // 21 --system-indigo
    [UIColor systemPurpleColor],                      // 22 --system-purple
    [UIColor systemPinkColor],                        // 23 --system-pink
    [UIColor systemGrayColor],                        // 24 --system-gray
    [UIColor whiteColor],                             // 25 --on-accent
  ];

  std::array<uint32_t, NUC_RN_COLOR_ROLE_COUNT> out{};
  const NSUInteger count =
      MIN(palette.count, static_cast<NSUInteger>(NUC_RN_COLOR_ROLE_COUNT));
  for (NSUInteger i = 0; i < count; ++i) {
    out[i] = packResolvedUIColor(palette[i], traits);
  }
  return out;
}

} // namespace

@interface NucRnFullTraitProbeView : UIView
@property(nonatomic, copy, nullable) void (^onEnvironmentChanged)(void);
@end

@implementation NucRnFullTraitProbeView

- (instancetype)initWithFrame:(CGRect)frame
{
  self = [super initWithFrame:frame];
  if (self != nil) {
    self.hidden = YES;
    self.userInteractionEnabled = NO;
    self.isAccessibilityElement = NO;
    self.accessibilityElementsHidden = YES;
    self.tag = 0;
    self.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;

    if (@available(iOS 17.0, *)) {
      __weak NucRnFullTraitProbeView *weakSelf = self;
      [self registerForTraitChanges:@[
        [UITraitUserInterfaceStyle class],
        [UITraitAccessibilityContrast class],
        [UITraitUserInterfaceLevel class],
      ]
                        withHandler:^(__kindof id<UITraitEnvironment> _Nonnull traitEnv,
                                      UITraitCollection *_Nonnull previousCollection) {
                          (void)traitEnv;
                          (void)previousCollection;
                          NucRnFullTraitProbeView *strongSelf = weakSelf;
                          if (strongSelf != nil && strongSelf.onEnvironmentChanged != nil) {
                            strongSelf.onEnvironmentChanged();
                          }
                        }];
    }
  }
  return self;
}

- (void)safeAreaInsetsDidChange
{
  [super safeAreaInsetsDidChange];
  if (self.onEnvironmentChanged != nil) {
    self.onEnvironmentChanged();
  }
}

- (void)tintColorDidChange
{
  [super tintColorDidChange];
  if (self.onEnvironmentChanged != nil) {
    self.onEnvironmentChanged();
  }
}

#if !defined(__IPHONE_17_0) || __IPHONE_OS_VERSION_MIN_REQUIRED < __IPHONE_17_0
- (void)traitCollectionDidChange:(UITraitCollection *)previousTraitCollection
{
  [super traitCollectionDidChange:previousTraitCollection];
  if (@available(iOS 17.0, *)) {
    return;
  }
  if (self.onEnvironmentChanged != nil) {
    self.onEnvironmentChanged();
  }
}
#endif

@end

@interface NucRnFullEnvironmentObserver : NSObject
@property(nonatomic, weak, nullable) UIWindow *observedWindow;
@property(nonatomic, strong, nullable) NucRnFullTraitProbeView *probeView;
@property(nonatomic, assign) BOOL syncing;
- (void)start;
- (void)syncAll;
@end

@implementation NucRnFullEnvironmentObserver

+ (instancetype)shared
{
  static NucRnFullEnvironmentObserver *instance = nil;
  static dispatch_once_t onceToken;
  dispatch_once(&onceToken, ^{
    instance = [[NucRnFullEnvironmentObserver alloc] init];
  });
  return instance;
}

- (void)start
{
  static dispatch_once_t onceToken;
  dispatch_once(&onceToken, ^{
    NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
    NSArray<NSNotificationName> *names = @[
      UIApplicationDidBecomeActiveNotification,
      UIWindowDidBecomeKeyNotification,
      UIDeviceOrientationDidChangeNotification,
      UIAccessibilityDarkerSystemColorsStatusDidChangeNotification,
      UIAccessibilityReduceMotionStatusDidChangeNotification,
    ];
    for (NSNotificationName name in names) {
      [nc addObserver:self selector:@selector(handleNotification:) name:name object:nil];
    }
  });
  [self syncAll];
}

- (void)handleNotification:(NSNotification *)notification
{
  (void)notification;
  [self syncAll];
}

- (void)attachProbeIfNeeded:(UIWindow * _Nullable)window
{
  if (window == nil) {
    return;
  }
  if (self.observedWindow == window && self.probeView != nil &&
      self.probeView.superview == window) {
    return;
  }
  [self.probeView removeFromSuperview];

  NucRnFullTraitProbeView *probe = [[NucRnFullTraitProbeView alloc] initWithFrame:window.bounds];
  self.observedWindow = window;
  self.probeView = probe;
  [window insertSubview:probe atIndex:0];
  __weak NucRnFullEnvironmentObserver *weakSelf = self;
  probe.onEnvironmentChanged = ^{
    [weakSelf syncAll];
  };
}

- (void)syncAll
{
  if (![NSThread isMainThread]) {
    dispatch_async(dispatch_get_main_queue(), ^{
      [self syncAll];
    });
    return;
  }
  if (self.syncing) {
    return;
  }
  self.syncing = YES;

  UIWindow *window = findKeyWindowOnMain();
  [self attachProbeIfNeeded:window];

  UITraitCollection *baseTraits =
      window != nil ? window.traitCollection : [UITraitCollection currentTraitCollection];
  if (baseTraits == nil) {
    baseTraits = [UITraitCollection traitCollectionWithUserInterfaceIdiom:UIUserInterfaceIdiomPhone];
  }

  const bool highContrast =
      (baseTraits.accessibilityContrast == UIAccessibilityContrastHigh) ||
      UIAccessibilityDarkerSystemColorsEnabled();
  const bool reducedMotion = UIAccessibilityIsReduceMotionEnabled();

  if (highContrast && baseTraits.accessibilityContrast != UIAccessibilityContrastHigh) {
    UITraitCollection *hcTrait =
        [UITraitCollection traitCollectionWithAccessibilityContrast:UIAccessibilityContrastHigh];
    baseTraits =
        [UITraitCollection traitCollectionWithTraitsFromCollections:@[ baseTraits, hcTrait ]];
  }

  const auto lightRoles = resolveRolesForStyle(window, baseTraits, UIUserInterfaceStyleLight);
  const auto darkRoles = resolveRolesForStyle(window, baseTraits, UIUserInterfaceStyleDark);
  nucss::rnlite::NucRnRuntime::setColorRoles(false, lightRoles.data(), lightRoles.size());
  nucss::rnlite::NucRnRuntime::setColorRoles(true, darkRoles.data(), darkRoles.size());

  nucss::rnlite::NucRnRuntime::setAccessibility(reducedMotion, highContrast);

  if (window != nil) {
    const UIEdgeInsets insets = window.safeAreaInsets;
    nucss::rnlite::NucRnRuntime::setSafeAreaInsets(
        static_cast<float>(insets.top),
        static_cast<float>(insets.right),
        static_cast<float>(insets.bottom),
        static_cast<float>(insets.left));
  }

  self.syncing = NO;
}

@end

@implementation NucRnFullColorRoles

+ (void)startObserving
{
  dispatch_async(dispatch_get_main_queue(), ^{
    [[NucRnFullEnvironmentObserver shared] start];
  });
}

+ (void)syncIfNeeded
{
  [[NucRnFullEnvironmentObserver shared] syncAll];
}

@end
