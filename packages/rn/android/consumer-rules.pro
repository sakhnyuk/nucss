# Keep MountingManager surface lookups and SurfaceMountingManager.updatePropsSynchronously
# used by NucRnNativeRuntime under R8/ProGuard.
-keepclassmembers class com.facebook.react.fabric.mounting.MountingManager {
    public com.facebook.react.fabric.mounting.SurfaceMountingManager getSurfaceManager(int);
    public com.facebook.react.fabric.mounting.SurfaceMountingManager getSurfaceManagerForView(int);
}
-keepclassmembers class com.facebook.react.fabric.mounting.SurfaceMountingManager {
    public void updatePropsSynchronously(int, com.facebook.react.bridge.ReadableMap);
}

# Keep ReactPackage, TurboModule, and ViewManager entry points and @ReactProp setters.
-keep class com.nucss.rn.NucRnPackage { *; }
-keep class com.nucss.rn.NucRnModule { *; }
-keep class com.nucss.rn.CssViewManager { *; }

# Keep JNI hybrid data, native methods, and C++ -> Kotlin callbacks on NucRnNativeRuntime.
-keep class com.nucss.rn.NucRnNativeRuntime {
    private com.facebook.jni.HybridData mHybridData;
    public void updateWatchedStatesFromNative(int);
    public int[] applyPreallocBatchFromNative(int, int[], long, long, com.facebook.react.bridge.ReadableNativeMap);
    public void scheduleMotionFromNative(int, double, long);
    public boolean applyMotionVisualPatchFromNative(int, com.facebook.react.bridge.ReadableNativeMap);
    public java.lang.String inspectNativeId(int, int);
    public static void dispatchMainFromNative(long);
    native <methods>;
}

# Keep C++ -> Kotlin zero-copy CssViewState callbacks on CssViewGroup.
-keepclassmembers class com.nucss.rn.CssViewGroup {
    public void onNativeMotionState(long, java.nio.ByteBuffer);
    public void onNativePaintState(long, java.nio.ByteBuffer, java.nio.ByteBuffer);
}
