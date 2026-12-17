package com.rnlitebench

import com.facebook.react.bridge.NativeModule
import com.facebook.react.bridge.ReactApplicationContext

// Keep the window capture module out of benchmark builds.
internal fun smokePixels(@Suppress("UNUSED_PARAMETER") context: ReactApplicationContext): NativeModule? = null
