package com.margelo.nitro.app.launchargs

import com.margelo.nitro.renderer.AndroidHost

class HybridLaunchArgs : HybridLaunchArgsSpec() {
  override fun get(name: String): String = AndroidHost.activity.intent?.getStringExtra(name) ?: ""

  companion object : HybridLaunchArgsSpec.Companion {
    override fun constructor() = HybridLaunchArgs()
  }
}
