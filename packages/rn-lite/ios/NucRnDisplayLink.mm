#import "NucRnDisplayLink.h"

#import <QuartzCore/QuartzCore.h>
#import <UIKit/UIKit.h>

#import <React/RCTComponentViewProtocol.h>
#import <React/RCTViewComponentView.h>
#include <react/renderer/components/text/ParagraphProps.h>
#include <react/renderer/components/view/ViewProps.h>

#include <cmath>
#include <typeinfo>

#include "NucRnPropsFastPath.h"

namespace {

RCTViewComponentView *findComponentViewByTagRecursive(UIView *root, NSInteger targetTag) {
  if (root == nil) {
    return nil;
  }
  if (root.tag == targetTag && [root isKindOfClass:[RCTViewComponentView class]]) {
    return static_cast<RCTViewComponentView *>(root);
  }
  for (UIView *subview in root.subviews) {
    RCTViewComponentView *found = findComponentViewByTagRecursive(subview, targetTag);
    if (found != nil) {
      return found;
    }
  }
  return nil;
}

RCTViewComponentView *findMountedComponentViewWithTag(NSInteger targetTag) {
  for (UIScene *scene in [UIApplication sharedApplication].connectedScenes) {
    if (![scene isKindOfClass:[UIWindowScene class]]) {
      continue;
    }
    UIWindowScene *windowScene = (UIWindowScene *)scene;
    for (UIWindow *window in windowScene.windows) {
      RCTViewComponentView *found = findComponentViewByTagRecursive(window, targetTag);
      if (found != nil) {
        return found;
      }
    }
  }
  return nil;
}

} // namespace

@interface NSObject (NucRnViewRegistryLookup)
- (nullable UIView *)viewForReactTag:(NSNumber *)reactTag;
@end

@implementation NucRnDisplayLink {
  CADisplayLink *_displayLink;
  dispatch_source_t _onceTimer;
  NSMapTable<NSNumber *, RCTViewComponentView *> *_viewCache;
  NSMutableSet<NSNumber *> *_missedTags;
  uint64_t _missCacheTick;
  uint8_t _desiredMode;
  double _desiredDelayMs;
  uint64_t _lastAppliedSeq;
  BOOL _inBackground;
}

+ (instancetype)sharedDriver
{
  static NucRnDisplayLink *sDriver = nil;
  static dispatch_once_t onceToken;
  dispatch_once(&onceToken, ^{
    sDriver = [[NucRnDisplayLink alloc] init];
  });
  return sDriver;
}

- (instancetype)init
{
  self = [super init];
  if (self != nil) {
    _viewCache = [NSMapTable strongToWeakObjectsMapTable];
    _missedTags = [NSMutableSet set];
    _missCacheTick = 0;
    _desiredMode = NUC_RN_WAKE_OFF;
    _desiredDelayMs = 0.0;
    _lastAppliedSeq = 0;
    if ([NSThread isMainThread]) {
      _inBackground =
          ([UIApplication sharedApplication].applicationState == UIApplicationStateBackground);
    } else {
      _inBackground = NO;
      __weak NucRnDisplayLink *weakSelf = self;
      dispatch_async(dispatch_get_main_queue(), ^{
        NucRnDisplayLink *strongSelf = weakSelf;
        if (strongSelf == nil) {
          return;
        }
        strongSelf->_inBackground =
            ([UIApplication sharedApplication].applicationState == UIApplicationStateBackground);
        if (strongSelf->_inBackground) {
          [strongSelf stopAllTimersOnMain];
        }
      });
    }

    [[NSNotificationCenter defaultCenter] addObserver:self
                                             selector:@selector(handleDidEnterBackground:)
                                                 name:UIApplicationDidEnterBackgroundNotification
                                               object:nil];
    [[NSNotificationCenter defaultCenter] addObserver:self
                                             selector:@selector(handleWillEnterForeground:)
                                                 name:UIApplicationWillEnterForegroundNotification
                                               object:nil];
  }
  return self;
}

- (void)dealloc
{
  [[NSNotificationCenter defaultCenter] removeObserver:self];
  [self stopAllTimersOnMain];
}

- (void)stopDisplayLinkOnMain
{
  if (_displayLink != nil) {
    [_displayLink invalidate];
    _displayLink = nil;
  }
}

- (void)cancelOnceTimerOnMain
{
  if (_onceTimer != nil) {
    dispatch_source_cancel(_onceTimer);
    _onceTimer = nil;
  }
}

- (void)stopAllTimersOnMain
{
  [self stopDisplayLinkOnMain];
  [self cancelOnceTimerOnMain];
}

- (void)applyDesiredScheduleOnMain
{
  if (_inBackground ||
      [UIApplication sharedApplication].applicationState == UIApplicationStateBackground) {
    _inBackground = YES;
    [self stopAllTimersOnMain];
    return;
  }

  if (_desiredMode == NUC_RN_WAKE_OFF) {
    [self stopAllTimersOnMain];
    return;
  }

  if (_desiredMode == NUC_RN_WAKE_EVERY_FRAME) {
    [self cancelOnceTimerOnMain];
    if (_displayLink == nil) {
      CADisplayLink *link = [CADisplayLink displayLinkWithTarget:self
                                                        selector:@selector(handleDisplayLink:)];
      if (@available(iOS 15.0, *)) {
        link.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
      }
      [link addToRunLoop:[NSRunLoop mainRunLoop] forMode:NSRunLoopCommonModes];
      _displayLink = link;
    }
    return;
  }

  // NUC_RN_WAKE_ONCE
  [self stopDisplayLinkOnMain];
  [self cancelOnceTimerOnMain];

  const double delayMs = (std::isfinite(_desiredDelayMs) && _desiredDelayMs > 0.0) ? _desiredDelayMs : 0.0;
  if (delayMs <= 0.5) {
    __weak NucRnDisplayLink *weakSelf = self;
    dispatch_async(dispatch_get_main_queue(), ^{
      NucRnDisplayLink *strongSelf = weakSelf;
      if (strongSelf == nil || strongSelf->_inBackground ||
          strongSelf->_desiredMode != NUC_RN_WAKE_ONCE) {
        return;
      }
      strongSelf->_desiredMode = NUC_RN_WAKE_OFF;
      nucss::rnlite::NucRnMotion::instance().onFrame(nucss::rnlite::NucRnMotion::nowMs());
    });
    return;
  }

  dispatch_source_t timer = dispatch_source_create(
      DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_main_queue());
  const int64_t delayNs = static_cast<int64_t>(std::llround(delayMs * 1000000.0));
  dispatch_source_set_timer(
      timer,
      dispatch_time(DISPATCH_TIME_NOW, delayNs),
      DISPATCH_TIME_FOREVER,
      1000000ull);
  __weak NucRnDisplayLink *weakSelf = self;
  dispatch_source_set_event_handler(timer, ^{
    NucRnDisplayLink *strongSelf = weakSelf;
    if (strongSelf == nil) {
      return;
    }
    [strongSelf cancelOnceTimerOnMain];
    if (strongSelf->_inBackground) {
      return;
    }
    strongSelf->_desiredMode = NUC_RN_WAKE_OFF;
    nucss::rnlite::NucRnMotion::instance().onFrame(nucss::rnlite::NucRnMotion::nowMs());
  });
  _onceTimer = timer;
  dispatch_resume(timer);
}

- (void)scheduleMode:(uint8_t)mode delayMs:(double)delayMs seq:(uint64_t)seq
{
  dispatch_block_t applyBlock = ^{
    if (seq < self->_lastAppliedSeq) {
      return;
    }
    self->_lastAppliedSeq = seq;
    self->_desiredMode = mode;
    self->_desiredDelayMs = delayMs;
    [self applyDesiredScheduleOnMain];
  };
  if ([NSThread isMainThread]) {
    applyBlock();
  } else {
    dispatch_async(dispatch_get_main_queue(), applyBlock);
  }
}

- (void)handleDisplayLink:(CADisplayLink *)link
{
  (void)link;
  if (_inBackground) {
    [self stopAllTimersOnMain];
    return;
  }
  nucss::rnlite::NucRnMotion::instance().onFrame(nucss::rnlite::NucRnMotion::nowMs());
}

- (void)handleDidEnterBackground:(NSNotification *)notification
{
  (void)notification;
  _inBackground = YES;
  [self stopAllTimersOnMain];
}

- (void)handleWillEnterForeground:(NSNotification *)notification
{
  (void)notification;
  _inBackground = NO;
  if (_desiredMode != NUC_RN_WAKE_OFF) {
    // Immediate catch-up tick on foreground resume.
    nucss::rnlite::NucRnMotion::instance().onFrame(nucss::rnlite::NucRnMotion::nowMs());
    [self applyDesiredScheduleOnMain];
  }
}

- (RCTViewComponentView *)resolveMountedViewOnMainForTag:(NSInteger)tag
{
  NSNumber *key = @(tag);
  RCTViewComponentView *cached = [_viewCache objectForKey:key];
  if (cached != nil && cached.tag == tag && cached.window != nil &&
      [cached isKindOfClass:[RCTViewComponentView class]]) {
    return cached;
  }
  if (cached != nil) {
    [_viewCache removeObjectForKey:key];
  }

  // O(1) lookup via RCTViewRegistry -> RCTComponentViewRegistry when injected by NucRnLiteModule.
  id registry = self.viewRegistry;
  if (registry != nil && [registry respondsToSelector:@selector(viewForReactTag:)]) {
    UIView *regView = [registry viewForReactTag:key];
    if (regView != nil && regView.window != nil &&
        [regView isKindOfClass:[RCTViewComponentView class]]) {
      RCTViewComponentView *cv = static_cast<RCTViewComponentView *>(regView);
      [_viewCache setObject:cv forKey:key];
      return cv;
    }
    return nil;
  }

  // Fallback window scan only when viewRegistry is unavailable, with short-lived miss cache
  // so hidden/unmounted tags do not walk the entire UIWindow tree on every frame.
  if ([_missedTags containsObject:key]) {
    return nil;
  }
  RCTViewComponentView *found = findMountedComponentViewWithTag(tag);
  if (found != nil && found.window != nil) {
    [_viewCache setObject:found forKey:key];
    return found;
  }
  [_missedTags addObject:key];
  return nil;
}

- (BOOL)applyVisualBatch:(const std::vector<nucss::rnlite::VisualFrameUpdate> &)batch
           fallbackNodes:(std::vector<std::pair<facebook::react::SurfaceId, facebook::react::Tag>> &)outFallbackNodes
{
  using namespace facebook::react;
  if (![NSThread isMainThread]) {
    for (const auto &upd : batch) {
      outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
    }
    return NO;
  }

  if ((++_missCacheTick & 0x0full) == 0 && _missedTags.count > 0) {
    [_missedTags removeAllObjects];
  }

  nucss::rnlite::FastPathCommitCache cache;

  for (const auto &upd : batch) {
    RCTViewComponentView *componentView =
        [self resolveMountedViewOnMainForTag:static_cast<NSInteger>(upd.tag)];
    if (componentView == nil) {
      outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
      continue;
    }

    // CRITICAL: Always read the view's live [view props] as oldProps so reversing to the
    // initial value (e.g. 1.0 -> 0.5 -> 1.0) always triggers CALayer update cleanly.
    Props::Shared oldProps = [componentView props];
    if (!oldProps || !upd.baselineProps) {
      outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
      continue;
    }

    const auto *baseView = dynamic_cast<const ViewProps *>(upd.baselineProps.get());
    if (baseView == nullptr) {
      outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
      continue;
    }

    Props::Shared newProps;
    uint64_t appliedVisual = 0;

    if (typeid(*oldProps) == typeid(ViewProps)) {
      const auto *curView = static_cast<const ViewProps *>(oldProps.get());
      auto cloned = nucss::rnlite::clonePropsObject(*curView, upd.surfaceId);
      nucss::rnlite::applyVisualPatchToViewProps(
          *cloned,
          *baseView,
          upd.patch.patch,
          upd.effPresentVisual,
          upd.inlineVisual,
          upd.inlineLayout,
          upd.effChangedVisual,
          upd.effResetVisual,
          cache,
          appliedVisual);
      newProps = std::move(cloned);
    } else if (typeid(*oldProps) == typeid(ParagraphProps)) {
      const auto *curPara = static_cast<const ParagraphProps *>(oldProps.get());
      auto cloned = nucss::rnlite::clonePropsObject(*curPara, upd.surfaceId);
      nucss::rnlite::applyVisualPatchToViewProps(
          *cloned,
          *baseView,
          upd.patch.patch,
          upd.effPresentVisual,
          upd.inlineVisual,
          upd.inlineLayout,
          upd.effChangedVisual,
          upd.effResetVisual,
          cache,
          appliedVisual);
      newProps = std::move(cloned);
    } else {
      // Subclass (e.g. Image, TextInput, custom view): safely fall back to ShadowTree::commit.
      outFallbackNodes.emplace_back(upd.surfaceId, upd.tag);
      continue;
    }

    [componentView updateProps:newProps oldProps:oldProps];
    [componentView finalizeUpdates:RNComponentViewUpdateMaskProps];
  }

  return YES;
}

@end
