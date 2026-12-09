#pragma once

#import <Foundation/Foundation.h>

#include <utility>
#include <vector>

#include "NucRnMotion.h"

NS_ASSUME_NONNULL_BEGIN

@class RCTViewRegistry;

// On-demand 60/120 Hz CADisplayLink + one-shot timer + direct RCTViewComponentView
// visual batch applier for @nucss/rn-lite on iOS.
@interface NucRnDisplayLink : NSObject

+ (instancetype)sharedDriver;

// Optional O(1) Fabric view registry injected by NucRnLiteModule (weak, thread-safe).
@property (atomic, weak, nullable) RCTViewRegistry *viewRegistry;

// Schedules next wake: NUC_RN_WAKE_OFF (0), NUC_RN_WAKE_EVERY_FRAME (1), NUC_RN_WAKE_ONCE (2).
// `seq` is a monotonic sequence number used to drop stale async main-thread dispatches.
- (void)scheduleMode:(uint8_t)mode delayMs:(double)delayMs seq:(uint64_t)seq;

// Applies visual-only motion frames directly to mounted RCTViewComponentView views
// on the Main Thread (zero folly::dynamic, zero Yoga, zero ShadowTree::commit).
// Unmounted or subclassed views are appended to outFallbackNodes for ShadowTree::commit.
- (BOOL)applyVisualBatch:(const std::vector<nucss::rnlite::VisualFrameUpdate> &)batch
           fallbackNodes:(std::vector<std::pair<facebook::react::SurfaceId, facebook::react::Tag>> &)outFallbackNodes;

@end

NS_ASSUME_NONNULL_END
