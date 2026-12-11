package com.nucss.rn

import com.facebook.react.BaseReactPackage
import com.facebook.react.bridge.NativeModule
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.module.model.ReactModuleInfo
import com.facebook.react.module.model.ReactModuleInfoProvider
import com.facebook.react.uimanager.ViewManager

class NucRnPackage : BaseReactPackage() {

  override fun getModule(name: String, reactContext: ReactApplicationContext): NativeModule? {
    return if (name == NucRnModule.NAME) {
      NucRnNativeRuntime.ensureLoaded()
      NucRnPaintHost.install(reactContext)
      NucRnModule(reactContext)
    } else {
      null
    }
  }

  override fun createViewManagers(
    reactContext: ReactApplicationContext,
  ): List<ViewManager<*, *>> {
    // Load `libnucss_rn_fabric.so` eagerly so `CssViewComponentDescriptor` is registered in
    // `CoreComponentsRegistry::sharedProviderRegistry()` before any `<CssView>` mounts.
    NucRnNativeRuntime.ensureLoaded()
    NucRnPaintHost.install(reactContext)
    return listOf(CssViewManager())
  }

  override fun getReactModuleInfoProvider(): ReactModuleInfoProvider {
    return ReactModuleInfoProvider {
      mapOf(
        NucRnModule.NAME to ReactModuleInfo(
          NucRnModule.NAME,
          NucRnModule::class.java.name,
          false,
          false,
          false,
          true,
        ),
      )
    }
  }
}
