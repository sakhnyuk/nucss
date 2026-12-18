package com.nucss.rnlite

import com.facebook.react.bridge.ReactApplicationContext
import com.nucss.rnfonts.NucRnFonts
import com.facebook.react.module.annotations.ReactModule
import com.facebook.react.turbomodule.core.interfaces.BindingsInstallerHolder
import com.facebook.react.turbomodule.core.interfaces.TurboModuleWithJSIBindings
import com.nucss.rnlite.specs.NativeNucRnLiteSpec

@ReactModule(name = NucRnLiteModule.NAME)
class NucRnLiteModule(reactContext: ReactApplicationContext) :
  NativeNucRnLiteSpec(reactContext),
  TurboModuleWithJSIBindings {

  private val nativeRuntime = NucRnNativeRuntime(reactContext)
  private val preallocPatcher = NucPreallocPatcher(nativeRuntime)
  private val stateObserver = NucStateObserver(reactContext, nativeRuntime)

  override fun getName(): String = NAME

  override fun getBindingsInstaller(): BindingsInstallerHolder {
    preallocPatcher.start()
    stateObserver.start()
    return nativeRuntime.createBindingsInstaller()
  }

  override fun install(): Boolean {
    preallocPatcher.start()
    stateObserver.start()
    return nativeRuntime.ensureInstalled()
  }

  override fun registerFont(data: String, family: String, embedded: String, alias: String, style: Double): String =
    NucRnFonts.register(reactApplicationContext, data, family, embedded, alias, style.toInt())

  override fun invalidate() {
    preallocPatcher.stop()
    stateObserver.stop()
    nativeRuntime.uninstall()
    super.invalidate()
  }

  companion object {
    const val NAME = "NucRnLite"
  }
}
