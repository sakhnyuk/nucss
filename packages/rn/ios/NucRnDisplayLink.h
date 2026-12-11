#pragma once

#import <Foundation/Foundation.h>

#include <utility>
#include <vector>

#include "NucRnMotion.h"

NS_ASSUME_NONNULL_BEGIN

@class RCTViewRegistry;

// On-demand 60/120 Hz CADisplayLink + one-shot timer + direct RCTViewComponentView
// visual batch applier for `@nucss/rn` on iOS (handles non-CssView motion frames and
// discrete CssView transition wakeups).
@interface NucRnFullDisplayLink : NSObject

+ (instancetype)sharedDriver;

// Optional O(1) Fabric view registry injected by NucRnModule (weak, thread-safe).
@property (atomic, weak, nullable) RCTViewRegistry *viewRegistry;

- (void)scheduleMode:(uint8_t)mode delayMs:(double)delayMs seq:(uint64_t)seq;

- (BOOL)applyVisualBatch:(const std::vector<nucss::rnlite::VisualFrameUpdate> &)batch
           fallbackNodes:(std::vector<std::pair<facebook::react::SurfaceId, facebook::react::Tag>> &)outFallbackNodes;

@end

NS_ASSUME_NONNULL_END
