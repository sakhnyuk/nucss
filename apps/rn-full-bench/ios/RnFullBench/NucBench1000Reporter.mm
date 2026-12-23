#import "NucBench1000Reporter.h"

#import <QuartzCore/QuartzCore.h>
#import <UIKit/UIKit.h>
#import <os/log.h>

#include <algorithm>
#include <cmath>
#include <vector>

@implementation NucBench1000Reporter {
  CADisplayLink *_displayLink;
  CFTimeInterval _lastTimestamp;
  double _targetFps;
  std::vector<double> _frameIntervalsMs;
}

RCT_EXPORT_MODULE(NucBench1000)

+ (BOOL)requiresMainQueueSetup
{
  return NO;
}

static double quantileFromSorted(const std::vector<double> &sorted, double p)
{
  if (sorted.empty()) {
    return 0.0;
  }
  const double clamped = std::max(0.0, std::min(1.0, p));
  const size_t idx = std::min(
      sorted.size() - 1,
      static_cast<size_t>(std::llround(static_cast<double>(sorted.size() - 1) * clamped)));
  return sorted[idx];
}

static double percentileFromSorted(const std::vector<double> &sorted, double p)
{
  if (sorted.empty()) {
    return 0.0;
  }
  const size_t raw = static_cast<size_t>(std::ceil((p / 100.0) * static_cast<double>(sorted.size())));
  const size_t idx = std::min(sorted.size() - 1, raw > 0 ? raw - 1 : 0);
  return sorted[idx];
}

- (void)handleDisplayLinkTick:(CADisplayLink *)link
{
  const CFTimeInterval ts = link.timestamp;
  if (_lastTimestamp > 0.0 && ts > _lastTimestamp) {
    _frameIntervalsMs.push_back((ts - _lastTimestamp) * 1000.0);
  }
  _lastTimestamp = ts;
}

RCT_EXPORT_METHOD(startFrameMonitor)
{
  dispatch_async(dispatch_get_main_queue(), ^{
    if (self->_displayLink != nil) {
      [self->_displayLink invalidate];
      self->_displayLink = nil;
    }
    self->_frameIntervalsMs.clear();
    self->_frameIntervalsMs.reserve(2048);
    self->_lastTimestamp = 0.0;
    const NSInteger maxFps = UIScreen.mainScreen.maximumFramesPerSecond;
    self->_targetFps = (maxFps > 0) ? static_cast<double>(maxFps) : 60.0;
    self->_displayLink = [CADisplayLink displayLinkWithTarget:self selector:@selector(handleDisplayLinkTick:)];
    [self->_displayLink addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
  });
}

RCT_EXPORT_METHOD(stopFrameMonitor:(RCTPromiseResolveBlock)resolve
                  rejecter:(RCTPromiseRejectBlock)reject)
{
  (void)reject;
  dispatch_async(dispatch_get_main_queue(), ^{
    if (self->_displayLink != nil) {
      [self->_displayLink invalidate];
      self->_displayLink = nil;
    }
    std::vector<double> intervals = self->_frameIntervalsMs;
    self->_frameIntervalsMs.clear();
    const double targetFps = self->_targetFps > 0.0 ? self->_targetFps : 60.0;
    const double budgetMs = 1000.0 / targetFps;
    const double dropThresholdMs = budgetMs * 1.5;

    size_t dropped = 0;
    double worstMs = 0.0;
    for (double dt : intervals) {
      if (dt > dropThresholdMs) {
        dropped += 1;
      }
      if (dt > worstMs) {
        worstMs = dt;
      }
    }
    std::sort(intervals.begin(), intervals.end());
    const size_t total = intervals.size();
    const double jankyPct = total > 0 ? (static_cast<double>(dropped) * 100.0 / static_cast<double>(total)) : 0.0;

    resolve(@{
      @"source": @"cadisplaylink",
      @"targetFps": @(targetFps),
      @"totalFrames": @(total),
      @"droppedFrames": @(dropped),
      @"jankyPct": @(jankyPct),
      @"frameP50Ms": @(quantileFromSorted(intervals, 0.5)),
      @"frameP90Ms": @(quantileFromSorted(intervals, 0.9)),
      @"frameP95Ms": @(percentileFromSorted(intervals, 95.0)),
      @"worstFrameMs": @(worstMs),
    });
  });
}

RCT_EXPORT_METHOD(writeResult:(NSString *)filename
                  contents:(NSString *)contents
                  resolver:(RCTPromiseResolveBlock)resolve
                  rejecter:(RCTPromiseRejectBlock)reject)
{
  NSURL *docs = [NSFileManager.defaultManager URLsForDirectory:NSDocumentDirectory inDomains:NSUserDomainMask].firstObject;
  if (docs == nil) {
    reject(@"E_NO_DOCS", @"Documents directory unavailable", nil);
    return;
  }
  NSString *safeName = [filename lastPathComponent];
  NSURL *dest = [docs URLByAppendingPathComponent:safeName];
  NSError *error = nil;
  BOOL ok = [contents writeToURL:dest atomically:YES encoding:NSUTF8StringEncoding error:&error];
  if (!ok) {
    reject(@"E_WRITE", error.localizedDescription ?: @"Failed to write result file", error);
    return;
  }
  static os_log_t benchLog = nil;
  static dispatch_once_t onceToken;
  dispatch_once(&onceToken, ^{
    benchLog = os_log_create("com.nucss.bench1000", "reporter");
  });
  os_log_info(benchLog, "[NucBench1000] wrote %{public}@", dest.path);
  NSLog(@"[NucBench1000] wrote %@", dest.path);
  resolve(dest.path);
}

RCT_EXPORT_METHOD(logLine:(NSString *)message)
{
  static os_log_t benchLog = nil;
  static dispatch_once_t onceToken;
  dispatch_once(&onceToken, ^{
    benchLog = os_log_create("com.nucss.bench1000", "reporter");
  });
  os_log_info(benchLog, "%{public}@", message);
  NSLog(@"%@", message);
}

// Smoke (src/smoke): what UIKit holds for a React tag. Fabric gives a mounted component view the
// tag as its `UIView.tag`; a flattened view has none.
RCT_EXPORT_METHOD(probeView:(double)tag
                  resolver:(RCTPromiseResolveBlock)resolve
                  rejecter:(RCTPromiseRejectBlock)reject)
{
  (void)reject;
  const NSInteger reactTag = static_cast<NSInteger>(tag);
  dispatch_async(dispatch_get_main_queue(), ^{
    UIView *found = nil;
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
      if (![scene isKindOfClass:[UIWindowScene class]]) {
        continue;
      }
      for (UIWindow *window in ((UIWindowScene *)scene).windows) {
        found = reactTag > 0 ? [window viewWithTag:reactTag] : nil;
        if (found != nil) {
          break;
        }
      }
      if (found != nil) {
        break;
      }
    }
    if (found == nil) {
      resolve(@{@"mounted" : @NO});
      return;
    }
    NSMutableArray<NSString *> *sublayers = [NSMutableArray array];
    for (CALayer *layer in found.layer.sublayers) {
      [sublayers addObject:NSStringFromClass([layer class])];
    }
    NSMutableArray<NSNumber *> *childTags = [NSMutableArray array];
    for (UIView *child in found.subviews) {
      [childTags addObject:@(child.tag)];
    }
    NSString *backgroundColor = @"";
    CGFloat r = 0, g = 0, b = 0, a = 0;
    if (found.backgroundColor != nil && [found.backgroundColor getRed:&r green:&g blue:&b alpha:&a]) {
      backgroundColor = [NSString stringWithFormat:@"#%02x%02x%02x%02x",
          (int)lround(r * 255), (int)lround(g * 255), (int)lround(b * 255), (int)lround(a * 255)];
    }
    const CGFloat scale = found.window.screen.scale > 0 ? found.window.screen.scale : UIScreen.mainScreen.scale;
    resolve(@{
      @"mounted" : @YES,
      @"className" : NSStringFromClass([found class]),
      @"sublayers" : sublayers,
      @"alpha" : @(found.alpha),
      @"backgroundColor" : backgroundColor,
      @"childCount" : @(childTags.count),
      @"childTags" : childTags,
      @"widthPx" : @(found.bounds.size.width * scale),
      @"heightPx" : @(found.bounds.size.height * scale),
    });
  });
}

@end
