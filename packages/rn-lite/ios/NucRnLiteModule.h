#import <Foundation/Foundation.h>

#ifdef RCT_NEW_ARCH_ENABLED
#import <NucRnLiteSpec/NucRnLiteSpec.h>
#import <React/RCTInvalidating.h>
#import <ReactCommon/RCTTurboModuleWithJSIBindings.h>

@interface NucRnLiteModule : NSObject <NativeNucRnLiteSpec, RCTTurboModuleWithJSIBindings, RCTInvalidating>
@end
#else
@interface NucRnLiteModule : NSObject
@end
#endif
