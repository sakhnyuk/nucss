#import <Foundation/Foundation.h>

// The generated spec requires Objective-C++. Swift imports this header as Objective-C.
#if defined(RCT_NEW_ARCH_ENABLED) && defined(__cplusplus)
#import <NucRnLiteSpec/NucRnLiteSpec.h>
#import <React/RCTInvalidating.h>
#import <ReactCommon/RCTTurboModuleWithJSIBindings.h>

@interface NucRnLiteModule : NSObject <NativeNucRnLiteSpec, RCTTurboModuleWithJSIBindings, RCTInvalidating>
@end
#else
@interface NucRnLiteModule : NSObject
@end
#endif
