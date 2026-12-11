#import <Foundation/Foundation.h>

#ifdef RCT_NEW_ARCH_ENABLED
#import <NucRnSpec/NucRnSpec.h>
#import <React/RCTInvalidating.h>
#import <ReactCommon/RCTTurboModuleWithJSIBindings.h>

@interface NucRnModule : NSObject <NativeNucRnSpec, RCTTurboModuleWithJSIBindings, RCTInvalidating>
@end
#else
@interface NucRnModule : NSObject
@end
#endif
