package com.nucss.rnlite

import com.facebook.react.BaseReactPackage
import com.facebook.react.bridge.NativeModule
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.module.model.ReactModuleInfo
import com.facebook.react.module.model.ReactModuleInfoProvider

class NucRnLitePackage : BaseReactPackage() {

  override fun getModule(name: String, reactContext: ReactApplicationContext): NativeModule? {
    return if (name == NucRnLiteModule.NAME) {
      NucRnLiteModule(reactContext)
    } else {
      null
    }
  }

  override fun getReactModuleInfoProvider(): ReactModuleInfoProvider {
    return ReactModuleInfoProvider {
      mapOf(
        NucRnLiteModule.NAME to ReactModuleInfo(
          NucRnLiteModule.NAME,
          NucRnLiteModule::class.java.name,
          false,
          false,
          false,
          true,
        ),
      )
    }
  }
}
