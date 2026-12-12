#import "NucRnPlatform.h"
#import "NucRnColorRoles.h"
#import "NucRnDisplayLink.h"

#import <UIKit/UIKit.h>
#import <os/log.h>

#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <vector>

#include "NucRnMotionStats.h"
#include "NucRnRuntime.h"
#include "nucss_rn.h"

#if __has_include(<NucssRn/NucssRn-Swift.h>)
#import <NucssRn/NucssRn-Swift.h>
#elif __has_include("NucssRn-Swift.h")
#import "NucssRn-Swift.h"
#else
@interface NucRnCssPaintBridge : NSObject
+ (void)configureHost;
@end
#endif

namespace {

UIView *findViewByTagRecursive(UIView *root, NSInteger targetTag) {
  if (root == nil) {
    return nil;
  }
  if (root.tag == targetTag) {
    return root;
  }
  for (UIView *subview in root.subviews) {
    UIView *found = findViewByTagRecursive(subview, targetTag);
    if (found != nil) {
      return found;
    }
  }
  return nil;
}

UIView *findMountedViewWithTag(NSInteger targetTag) {
  for (UIScene *scene in [UIApplication sharedApplication].connectedScenes) {
    if (![scene isKindOfClass:[UIWindowScene class]]) {
      continue;
    }
    UIWindowScene *windowScene = (UIWindowScene *)scene;
    for (UIWindow *window in windowScene.windows) {
      UIView *found = findViewByTagRecursive(window, targetTag);
      if (found != nil) {
        return found;
      }
    }
  }
  return nil;
}

} // namespace

API_AVAILABLE(ios(13.4))
@interface NucRnFullHoverTracker : NSObject <UIGestureRecognizerDelegate>
+ (instancetype)sharedTracker;
- (void)setHoverEnabled:(BOOL)enabled;
@end

@implementation NucRnFullHoverTracker {
  BOOL _enabled;
  NSMapTable<UIWindow *, UIHoverGestureRecognizer *> *_recognizers;
  facebook::react::SurfaceId _lastSurfaceId;
  facebook::react::Tag _lastLeafTag;
}

+ (instancetype)sharedTracker
{
  static NucRnFullHoverTracker *sTracker = nil;
  static dispatch_once_t onceToken;
  dispatch_once(&onceToken, ^{
    sTracker = [[NucRnFullHoverTracker alloc] init];
  });
  return sTracker;
}

- (instancetype)init
{
  self = [super init];
  if (self != nil) {
    _enabled = NO;
    _recognizers = [NSMapTable weakToStrongObjectsMapTable];
    _lastSurfaceId = -1;
    _lastLeafTag = 0;
  }
  return self;
}

- (void)setHoverEnabled:(BOOL)enabled
{
  dispatch_async(dispatch_get_main_queue(), ^{
    if (self->_enabled == enabled) {
      if (enabled) {
        [self attachToAllWindows];
      }
      return;
    }
    self->_enabled = enabled;
    if (enabled) {
      [[NSNotificationCenter defaultCenter] addObserver:self
                                               selector:@selector(windowDidBecomeVisible:)
                                                   name:UIWindowDidBecomeVisibleNotification
                                                 object:nil];
      [self attachToAllWindows];
    } else {
      [[NSNotificationCenter defaultCenter] removeObserver:self
                                                      name:UIWindowDidBecomeVisibleNotification
                                                    object:nil];
      [self detachAllWindows];
    }
  });
}

- (void)windowDidBecomeVisible:(NSNotification *)notification
{
  if (!_enabled) {
    return;
  }
  UIWindow *window = notification.object;
  if ([window isKindOfClass:[UIWindow class]]) {
    [self attachToWindow:window];
  }
}

- (void)attachToAllWindows
{
  for (UIScene *scene in [UIApplication sharedApplication].connectedScenes) {
    if (![scene isKindOfClass:[UIWindowScene class]]) {
      continue;
    }
    UIWindowScene *windowScene = (UIWindowScene *)scene;
    for (UIWindow *window in windowScene.windows) {
      [self attachToWindow:window];
    }
  }
}

- (void)attachToWindow:(UIWindow *)window
{
  if (window == nil || [_recognizers objectForKey:window] != nil) {
    return;
  }
  UIHoverGestureRecognizer *rec =
      [[UIHoverGestureRecognizer alloc] initWithTarget:self action:@selector(handleHover:)];
  rec.cancelsTouchesInView = NO;
  rec.delaysTouchesBegan = NO;
  rec.delaysTouchesEnded = NO;
  rec.delegate = self;
  if (@available(iOS 13.4, *)) {
    rec.allowedTouchTypes = @[ @(UITouchTypeIndirectPointer), @(UITouchTypePencil) ];
  }
  [window addGestureRecognizer:rec];
  [_recognizers setObject:rec forKey:window];
}

- (void)detachAllWindows
{
  for (UIWindow *window in [[_recognizers keyEnumerator] allObjects]) {
    UIHoverGestureRecognizer *rec = [_recognizers objectForKey:window];
    if (rec != nil) {
      [window removeGestureRecognizer:rec];
    }
  }
  [_recognizers removeAllObjects];
  if (_lastSurfaceId >= 0) {
    nucss::rnlite::NucRnRuntime::clearHoverSurface(_lastSurfaceId);
    _lastSurfaceId = -1;
    _lastLeafTag = 0;
  }
}

- (BOOL)gestureRecognizer:(UIGestureRecognizer *)gestureRecognizer
    shouldRecognizeSimultaneouslyWithGestureRecognizer:(UIGestureRecognizer *)otherGestureRecognizer
{
  return YES;
}

- (void)handleHover:(UIHoverGestureRecognizer *)recognizer
{
  if (!_enabled) {
    return;
  }
  UIView *windowView = recognizer.view;
  if (windowView == nil) {
    return;
  }
  if (recognizer.state == UIGestureRecognizerStateEnded ||
      recognizer.state == UIGestureRecognizerStateCancelled ||
      recognizer.state == UIGestureRecognizerStateFailed) {
    if (_lastSurfaceId >= 0) {
      nucss::rnlite::NucRnRuntime::clearHoverSurface(_lastSurfaceId);
      _lastSurfaceId = -1;
      _lastLeafTag = 0;
    }
    return;
  }

  const CGPoint loc = [recognizer locationInView:windowView];
  UIView *hit = [windowView hitTest:loc withEvent:nil];
  std::vector<facebook::react::Tag> path;
  facebook::react::SurfaceId surfaceId = -1;
  facebook::react::Tag leafTag = 0;

  SEL surfaceSel = NSSelectorFromString(@"surface");
  SEL rootTagSel = NSSelectorFromString(@"rootTag");
  UIView *cur = hit;
  int guard = 0;
  while (cur != nil && guard < 256) {
    if (cur.tag > 0) {
      const auto t = static_cast<facebook::react::Tag>(cur.tag);
      if (leafTag == 0) {
        leafTag = t;
      }
      path.push_back(t);
      if ((t % 10) == 1) {
        surfaceId = static_cast<facebook::react::SurfaceId>(t);
      }
    }
    if (surfaceId < 0 && [cur respondsToSelector:surfaceSel]) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Warc-performSelector-leaks"
      id surf = [cur performSelector:surfaceSel];
      if (surf != nil && [surf respondsToSelector:rootTagSel]) {
        id rtObj = [surf valueForKey:@"rootTag"];
        if ([rtObj isKindOfClass:[NSNumber class]]) {
          surfaceId = static_cast<facebook::react::SurfaceId>([(NSNumber *)rtObj intValue]);
        }
      }
#pragma clang diagnostic pop
    }
    cur = cur.superview;
    guard++;
  }

  if (surfaceId < 0 || path.empty()) {
    if (_lastSurfaceId >= 0) {
      nucss::rnlite::NucRnRuntime::clearHoverSurface(_lastSurfaceId);
      _lastSurfaceId = -1;
      _lastLeafTag = 0;
    }
    return;
  }

  if (surfaceId == _lastSurfaceId && leafTag == _lastLeafTag) {
    return;
  }
  if (_lastSurfaceId >= 0 && _lastSurfaceId != surfaceId) {
    nucss::rnlite::NucRnRuntime::clearHoverSurface(_lastSurfaceId);
  }
  _lastSurfaceId = surfaceId;
  _lastLeafTag = leafTag;
  nucss::rnlite::NucRnRuntime::setHoverTags(surfaceId, path);
}

@end

@implementation NucRnFullPlatform

+ (void)configure
{
  static dispatch_once_t onceToken;
  dispatch_once(&onceToken, ^{
    if ([[NSUserDefaults standardUserDefaults] boolForKey:@"NucRnMotionStats"]) {
      nucss::rnlite::NucRnMotionStats::instance().setEnabled(true);
    }

    os_log_t logHandle = os_log_create("com.nucss.rn", "fabric");

    nucss::rnlite::NucRnRuntime::setPlatformLogger([logHandle](const std::string &line) {
      os_log_info(logHandle, "%{public}s", line.c_str());
#ifdef DEBUG
      NSLog(@"%s", line.c_str());
#endif
    });

    nucss::rnlite::NucRnRuntime::setPlatformDispatchMain([](void (*fn)()) {
      dispatch_async(dispatch_get_main_queue(), ^{
        if (fn != nullptr) {
          fn();
        }
      });
    });

    nucss::rnlite::NucRnRuntime::setPlatformNativeIdInspector(
        [](facebook::react::SurfaceId /*surfaceId*/, facebook::react::Tag tag)
            -> std::optional<std::string> {
          auto lookupOnMain = [tag]() -> std::optional<std::string> {
            UIView *view = findMountedViewWithTag((NSInteger)tag);
            if (view == nil) {
              return std::nullopt;
            }
            NSString *nativeIdStr = nil;
            SEL nativeIdSel = NSSelectorFromString(@"nativeId");
            if ([view respondsToSelector:nativeIdSel]) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Warc-performSelector-leaks"
              id val = [view performSelector:nativeIdSel];
#pragma clang diagnostic pop
              if ([val isKindOfClass:[NSString class]]) {
                nativeIdStr = [(NSString *)val copy];
              }
            }
            if (nativeIdStr == nil && view.accessibilityIdentifier != nil) {
              nativeIdStr = [view.accessibilityIdentifier copy];
            }
            if (nativeIdStr != nil) {
              return std::string([nativeIdStr UTF8String]);
            }
            return std::nullopt;
          };

          if ([NSThread isMainThread]) {
            return lookupOnMain();
          }

          struct SharedResult {
            std::mutex mutex;
            std::optional<std::string> value;
          };
          auto shared = std::make_shared<SharedResult>();
          dispatch_semaphore_t sem = dispatch_semaphore_create(0);
          dispatch_async(dispatch_get_main_queue(), ^{
            auto val = lookupOnMain();
            {
              std::lock_guard<std::mutex> lock(shared->mutex);
              shared->value = std::move(val);
            }
            dispatch_semaphore_signal(sem);
          });

          const dispatch_time_t timeout =
              dispatch_time(DISPATCH_TIME_NOW, static_cast<int64_t>(250) * NSEC_PER_MSEC);
          if (dispatch_semaphore_wait(sem, timeout) != 0) {
            return std::nullopt;
          }
          std::lock_guard<std::mutex> lock(shared->mutex);
          return shared->value;
        });

    nucss::rnlite::NucRnRuntime::setPlatformSvgInvalidator(
        [](facebook::react::SurfaceId /*surfaceId*/, facebook::react::Tag tag) {
          dispatch_async(dispatch_get_main_queue(), ^{
            UIView *view = findMountedViewWithTag((NSInteger)tag);
            if (view == nil) {
              return;
            }
            SEL invSel = NSSelectorFromString(@"invalidate");
            if ([view respondsToSelector:invSel]) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Warc-performSelector-leaks"
              [view performSelector:invSel];
#pragma clang diagnostic pop
            }
            [view setNeedsDisplay];
          });
        });

    nucss::rnlite::NucRnRuntime::setPlatformWatchedStatesListener([](uint32_t mask) {
      if (@available(iOS 13.4, *)) {
        const BOOL watchHover = ((mask & NUC_RN_STATE_HOVER) != 0) ? YES : NO;
        [[NucRnFullHoverTracker sharedTracker] setHoverEnabled:watchHover];
      }
    });

    nucss::rnlite::NucRnRuntime::setPlatformMotionScheduler(
        [](uint8_t mode, double delayMs, uint64_t seq) {
          [[NucRnFullDisplayLink sharedDriver] scheduleMode:mode delayMs:delayMs seq:seq];
        });

    nucss::rnlite::NucRnRuntime::setPlatformVisualBatchApplier(
        [](const std::vector<nucss::rnlite::VisualFrameUpdate> &batch,
           std::vector<std::pair<facebook::react::SurfaceId, facebook::react::Tag>> &fallbackNodes)
            -> bool {
          return [[NucRnFullDisplayLink sharedDriver] applyVisualBatch:batch
                                                         fallbackNodes:fallbackNodes] == YES;
        });

    dispatch_async(dispatch_get_main_queue(), ^{
      [NucRnCssPaintBridge configureHost];
    });

    [NucRnFullColorRoles startObserving];

    nucss::rnlite::NucRnRuntime::logLine("[nucss-rn] iOS full platform configured");
  });
}

@end
