#pragma once

#import <React/RCTViewComponentView.h>

NS_ASSUME_NONNULL_BEGIN

// Fabric ComponentView for `@nucss/rn` `<CssView>` (`NucCssView`).
// Renders CSS visual styles via `CssPaint` / `CssMotion` (`NucRnCssPaintBridge`) from
// `ConcreteState<CssViewState>` while preserving full `RCTViewComponentView` compatibility
// for events, accessibility, subview mounting, and view recycling (`prepareForRecycle`).
@interface CssViewComponentView : RCTViewComponentView

@end

NS_ASSUME_NONNULL_END
