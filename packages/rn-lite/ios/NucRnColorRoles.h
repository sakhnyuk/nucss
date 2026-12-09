#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

@interface NucRnColorRoles : NSObject

// Starts observing UIKit trait, tint, accessibility, and window safe-area changes on the main thread.
+ (void)startObserving;

// Synchronizes platform color roles, accessibility flags, and safe-area insets immediately (safe from any thread).
+ (void)syncIfNeeded;

@end

NS_ASSUME_NONNULL_END
