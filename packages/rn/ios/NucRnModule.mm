#import "NucRnModule.h"
#import "NucRnColorRoles.h"
#import "NucRnDisplayLink.h"
#import "NucRnPlatform.h"

#ifdef RCT_NEW_ARCH_ENABLED
#include <memory>
#include <react/renderer/scheduler/Scheduler.h>
#include <react/renderer/uimanager/UIManagerBinding.h>

#include "NucRnRuntime.h"
#include "NucRnFonts.h"
#endif

@implementation NucRnModule

@synthesize viewRegistry_DEPRECATED = _viewRegistry_DEPRECATED;

RCT_EXPORT_MODULE(NucRn)

#ifdef RCT_NEW_ARCH_ENABLED

- (void)installJSIBindingsWithRuntime:(facebook::jsi::Runtime &)runtime
                          callInvoker:(const std::shared_ptr<facebook::react::CallInvoker> &)callinvoker
{
  [NucRnFullPlatform configure];
  if (self.viewRegistry_DEPRECATED != nil) {
    [NucRnFullDisplayLink sharedDriver].viewRegistry = self.viewRegistry_DEPRECATED;
  }

  // Obtain the real std::shared_ptr<UIManager> owned by Scheduler instead of aliasing
  // UIManagerBinding's control block, so main-thread locking/release during reload can never
  // destroy UIManagerBinding's jsi::Function after ~HermesRuntime().
  auto binding = facebook::react::UIManagerBinding::getBinding(runtime);
  std::shared_ptr<facebook::react::UIManager> uiManager;
  if (binding) {
    auto *delegate = binding->getUIManager().getDelegate();
    if (auto *scheduler = dynamic_cast<facebook::react::Scheduler *>(delegate)) {
      uiManager = scheduler->getUIManager();
    }
  }
  if (!uiManager) {
    nucss::rnlite::NucRnRuntime::logLine(
        "[nucss-rn] iOS: UIManager not yet available from Scheduler; will attach lazily on first JSI call");
  }
  nucss::rnlite::NucRnRuntime::install(
      runtime, uiManager, /*installFabricEventListener=*/true, callinvoker);
  [NucRnFullColorRoles syncIfNeeded];
}

- (NSString *)registerFont:(NSString *)data
                    family:(NSString *)family
                  embedded:(NSString *)embedded
                     alias:(NSString *)alias
                     style:(double)style
{
  return NucRnRegisterFont(data);
}

- (NSNumber *)install
{
  [NucRnFullPlatform configure];
  if (self.viewRegistry_DEPRECATED != nil) {
    [NucRnFullDisplayLink sharedDriver].viewRegistry = self.viewRegistry_DEPRECATED;
  }
  return @YES;
}

- (void)invalidate
{
  NucRnFullDisplayLink *driver = [NucRnFullDisplayLink sharedDriver];
  if (self.viewRegistry_DEPRECATED != nil && driver.viewRegistry == self.viewRegistry_DEPRECATED) {
    driver.viewRegistry = nil;
  }
  nucss::rnlite::NucRnRuntime::uninstall();
}

- (std::shared_ptr<facebook::react::TurboModule>)getTurboModule:
    (const facebook::react::ObjCTurboModule::InitParams &)params
{
  return std::make_shared<facebook::react::NativeNucRnSpecJSI>(params);
}

#endif

@end
