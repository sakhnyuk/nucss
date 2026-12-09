# Keep MountingManager.updatePropsSynchronously used by NucRnNativeRuntime
# so Android preallocated views receive synchronous CSS updates without triggering
# FabricUIManager's permanent storeSynchronousMountPropsOverride under R8/ProGuard.
-keepclassmembers class com.facebook.react.fabric.mounting.MountingManager {
    public void updatePropsSynchronously(int, com.facebook.react.bridge.ReadableMap);
}
