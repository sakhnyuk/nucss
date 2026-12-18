// The platform-independent part of the Android painter (`../src/main/java/com/margelo/nitro/css/paint`) and of the
// animator (`…/css/motion`) built and tested on the JVM, without Android: the ports of ios/Paint's WireValues,
// ColorMath, BoxGeometry and Codes; the motion records, curves, timing and a view's runs.
pluginManagement {
  repositories {
    gradlePluginPortal()
    mavenCentral()
  }
}

dependencyResolutionManagement {
  repositories {
    mavenCentral()
  }
}

rootProject.name = "nucss-paint-jvm-tests"
