# Keep MountingManager.updatePropsSynchronously used by NucRnNativeRuntime
# so Android preallocated views receive synchronous CSS updates without triggering
# FabricUIManager's permanent storeSynchronousMountPropsOverride under R8/ProGuard.
-keepclassmembers class com.facebook.react.fabric.mounting.MountingManager {
    public void updatePropsSynchronously(int, com.facebook.react.bridge.ReadableMap);
}

# Private fbjni batch callback and the per-View claim made before a setter.
-keep class com.nucss.rnlite.NucRnNativeRuntime {
    public int[] applyPreallocBatchFromNative(int, int[], long, long, com.facebook.react.bridge.ReadableNativeMap);
    private native long nativeClaimPrealloc(int, int, long, long);
}
