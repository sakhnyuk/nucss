package com.nucss.rn

import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.module.annotations.ReactModule
import com.facebook.react.turbomodule.core.interfaces.BindingsInstallerHolder
import com.facebook.react.turbomodule.core.interfaces.TurboModuleWithJSIBindings
import com.nucss.rn.specs.NativeNucRnSpec

@ReactModule(name = NucRnModule.NAME)
class NucRnModule(private val appContext: ReactApplicationContext) :
  NativeNucRnSpec(appContext),
  TurboModuleWithJSIBindings {

  private val nativeRuntime = NucRnNativeRuntime(appContext)
  private val preallocPatcher = NucPreallocPatcher(nativeRuntime)
  private val stateObserver = NucStateObserver(appContext, nativeRuntime)

  override fun getName(): String = NAME

  override fun getBindingsInstaller(): BindingsInstallerHolder {
    NucRnPaintHost.install(appContext)
    preallocPatcher.start()
    stateObserver.start()
    return nativeRuntime.createBindingsInstaller()
  }

  override fun install(): Boolean {
    NucRnPaintHost.install(appContext)
    preallocPatcher.start()
    stateObserver.start()
    return nativeRuntime.ensureInstalled()
  }

  override fun invalidate() {
    preallocPatcher.stop()
    stateObserver.stop()
    nativeRuntime.uninstall()
    NucRnPaintHost.uninstall(appContext)
    super.invalidate()
  }

  companion object {
    const val NAME = "NucRn"
  }
}
