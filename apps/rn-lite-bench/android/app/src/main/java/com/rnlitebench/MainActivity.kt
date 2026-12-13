package com.rnlitebench

import android.os.Bundle
import com.facebook.react.ReactActivity
import com.facebook.react.ReactActivityDelegate
import com.facebook.react.defaults.DefaultNewArchitectureEntryPoint.fabricEnabled
import com.facebook.react.defaults.DefaultReactActivityDelegate

class MainActivity : ReactActivity() {

  override fun getMainComponentName(): String = "RnLiteBench"

  override fun createReactActivityDelegate(): ReactActivityDelegate =
    object : DefaultReactActivityDelegate(this, mainComponentName, fabricEnabled) {
      override fun getLaunchOptions(): Bundle? {
        val extras = intent?.extras ?: return null
        val keys = listOf(
          "NucBench1000",
          "NucBenchRuns",
          "NucBenchSizes",
          "NucBenchMode",
          "NucBenchOnly",
          "NucBenchDelay",
          "NucBenchResultFile",
          "NucSmokeResultFile",
          "NucSmokeOnly",
        )
        val out = Bundle()
        for (key in keys) {
          if (extras.containsKey(key)) {
            val value = extras.getString(key)
            if (value != null) {
              out.putString(key, value)
            }
          }
        }
        return if (out.isEmpty) null else out
      }
    }
}
